package com.shiwushuifeng.rayload

import android.app.ActivityManager
import android.app.KeyguardManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.provider.Settings
import android.util.Log
import android.view.WindowManager
import java.io.File
import java.util.Locale
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

/**
 * Keeps the Android overlay alive and feeds it the Rust pump snapshot.
 *
 * The visual overlay itself is a transparent WebView ([FloatOrbWebOverlay]) so
 * the capsule and the expanded panel share the Speedometer markup and palette.
 * This service owns the lifecycle, polls `float-orb.json` once a second, and
 * accepts pause/resume commands written back to `float-orb-command.json`.
 */
class FloatOrbService : Service() {
  private lateinit var windowManager: WindowManager
  private var webOverlay: FloatOrbWebOverlay? = null
  @Volatile private var lastStatus: OrbStatus? = null
  @Volatile private var destroyed = false
  private var stalePollCount = 0
  private var pollInFlight = false
  private val handler = Handler(Looper.getMainLooper())
  private val ioExecutor: ExecutorService = Executors.newSingleThreadExecutor()

  private val screenReceiver = object : BroadcastReceiver() {
    override fun onReceive(context: Context?, intent: Intent?) {
      if (destroyed) return
      when (intent?.action) {
        Intent.ACTION_SCREEN_OFF -> {
          handler.removeCallbacks(poll)
          hideOrb()
        }
        Intent.ACTION_SCREEN_ON, Intent.ACTION_USER_PRESENT -> {
          if (isEnabled(this@FloatOrbService) && isScreenInteractiveAndUnlocked()) {
            stalePollCount = 0
            handler.removeCallbacks(poll)
            handler.post(poll)
          }
        }
      }
    }
  }

  private val poll: Runnable = object : Runnable {
    override fun run() {
      if (destroyed) return
      if (!isEnabled(this@FloatOrbService)) {
        stopSelf()
        return
      }
      if (!isScreenInteractiveAndUnlocked()) {
        hideOrb()
        return
      }
      if (!Settings.canDrawOverlays(this@FloatOrbService)) {
        hideOrb()
        handler.postDelayed(this, STATUS_INTERVAL_MS)
        return
      }
      if (pollInFlight) {
        handler.postDelayed(this, STATUS_INTERVAL_MS)
        return
      }
      pollInFlight = true
      runCatching {
        ioExecutor.execute {
          val status = readStatus()
          handler.post {
            pollInFlight = false
            if (destroyed) return@post
            if (!isEnabled(this@FloatOrbService)) {
              stopSelf()
              return@post
            }
            if (!isScreenInteractiveAndUnlocked()) {
              hideOrb()
              return@post
            }
            if (status == null || !status.fresh) {
              hideOrb()
              stalePollCount += 1
              if (stalePollCount >= MAX_STALE_POLLS) {
                stopSelf()
                return@post
              }
            } else {
              stalePollCount = 0
              lastStatus = status
              showOrb()
            }
            handler.postDelayed(poll, STATUS_INTERVAL_MS)
          }
        }
      }.onFailure {
        pollInFlight = false
      }
    }
  }

  override fun onCreate() {
    super.onCreate()
    windowManager = getSystemService(Context.WINDOW_SERVICE) as WindowManager
    val filter = IntentFilter().apply {
      addAction(Intent.ACTION_SCREEN_OFF)
      addAction(Intent.ACTION_SCREEN_ON)
      addAction(Intent.ACTION_USER_PRESENT)
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      registerReceiver(screenReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
    } else {
      registerReceiver(screenReceiver, filter)
    }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (!isEnabled(this)) {
      stopSelf()
      return START_NOT_STICKY
    }
    stalePollCount = 0
    handler.removeCallbacks(poll)
    if (isScreenInteractiveAndUnlocked()) {
      handler.post(poll)
    } else {
      hideOrb()
    }
    return START_NOT_STICKY
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    webOverlay?.onConfigurationChanged()
  }

  override fun onDestroy() {
    destroyed = true
    runCatching { unregisterReceiver(screenReceiver) }
    handler.removeCallbacksAndMessages(null)
    ioExecutor.shutdownNow()
    hideOrb()
    super.onDestroy()
  }

  private fun isScreenInteractiveAndUnlocked(): Boolean {
    val power = getSystemService(Context.POWER_SERVICE) as? PowerManager
    val keyguard = getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
    val interactive = power?.isInteractive ?: true
    val locked = keyguard?.isKeyguardLocked ?: false
    return interactive && !locked
  }

  override fun onBind(intent: Intent?): IBinder? = null

  private fun showOrb() {
    if (webOverlay != null) return
    if (!Settings.canDrawOverlays(this)) return

    val overlay = FloatOrbWebOverlay(
      this,
      windowManager,
      object : FloatOrbWebOverlay.Callbacks {
        override fun statusJson(): String = currentStatusJson()

        override fun command(action: String, gids: List<String>): Boolean =
          commandFromOverlay(action, gids)

        override fun commandAction(action: String, payload: String): Boolean =
          commandActionFromOverlay(action, payload)

        override fun openApp(): Boolean = this@FloatOrbService.openApp()

        override fun log(message: String) {
          Log.d(TAG, message)
        }
      },
    )
    if (!overlay.show()) {
      stopSelf()
      return
    }
    webOverlay = overlay
  }

  private fun hideOrb() {
    webOverlay?.hide()
    webOverlay = null
  }

  private fun openApp(): Boolean {
    webOverlay?.collapse()
    val intent = Intent(this, MainActivity::class.java).apply {
      flags = Intent.FLAG_ACTIVITY_NEW_TASK or
        Intent.FLAG_ACTIVITY_SINGLE_TOP or
        Intent.FLAG_ACTIVITY_CLEAR_TOP
    }
    // Android 12+ blocks background activity starts, so first try to bring the
    // existing Rayload task to the front without launching a new Activity.
    val activityManager = getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
    val moved = runCatching {
      val task = activityManager.appTasks.firstOrNull() ?: return@runCatching false
      task.moveToFront()
      true
    }.getOrDefault(false)
    if (moved) return true

    val started = runCatching {
      startActivity(intent)
      true
    }.getOrDefault(false)
    if (started) return true

    return runCatching {
      val pending = PendingIntent.getActivity(
        this,
        0,
        intent,
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
      )
      pending.send()
      true
    }.getOrElse { error ->
      Log.w(TAG, "openApp failed: ${error.message}")
      false
    }
  }

  private fun readStatus(): OrbStatus? {
    val file = File(filesDir, STATUS_FILE)
    if (!file.isFile) return null
    return runCatching {
      val json = JSONObject(file.readText())
      val updatedAt = json.optLong("updatedAt", 0L)
      val age = System.currentTimeMillis() - updatedAt
      val fresh = updatedAt > 0 && age in -CLOCK_SKEW_TOLERANCE_MS..STATUS_TTL_MS
      val tasks = mutableListOf<OrbTask>()
      json.optJSONArray("tasks")?.let { array ->
        for (index in 0 until array.length()) {
          val item = array.optJSONObject(index) ?: continue
          tasks += OrbTask(
            gid = item.optString("gid"),
            name = item.optString("name"),
            status = item.optString("status"),
            progress = item.optInt("progress", 0).coerceIn(0, 100),
            speed = item.optLong("speed", 0L).coerceAtLeast(0L),
            completed = item.optLong("completed", 0L).coerceAtLeast(0L),
            total = item.optLong("total", 0L).coerceAtLeast(0L),
            remaining = item.optLong("remaining", 0L).coerceAtLeast(0L),
            eta = item.optLong("eta", 0L).coerceAtLeast(0L),
          )
        }
      }
      val fallbackActive = tasks.count { it.status == "active" }
      val fallbackWaiting = tasks.count { it.status == "waiting" || it.status == "paused" }
      val lanPeers = mutableListOf<OrbLanPeer>()
      json.optJSONArray("lanPeers")?.let { array ->
        for (index in 0 until array.length()) {
          val item = array.optJSONObject(index) ?: continue
          lanPeers += OrbLanPeer(
            id = item.optString("id"),
            name = item.optString("name"),
            downloadSpeed = item.optLong("downloadSpeed", 0L).coerceAtLeast(0L),
            activeTasks = item.optInt("activeTasks", 0).coerceAtLeast(0),
          )
        }
      }
      OrbStatus(
        visible = json.optBoolean("visible", false),
        active = json.optBoolean("active", false),
        paused = json.optBoolean("paused", false),
        count = json.optInt("count", 0).coerceAtLeast(0),
        activeCount = if (json.has("activeCount")) {
          json.optInt("activeCount", fallbackActive).coerceAtLeast(0)
        } else {
          fallbackActive
        },
        waitingCount = if (json.has("waitingCount")) {
          json.optInt("waitingCount", fallbackWaiting).coerceAtLeast(0)
        } else {
          fallbackWaiting
        },
        progress = json.optInt("progress", 0).coerceIn(0, 100),
        speed = json.optLong("speed", 0L).coerceAtLeast(0L),
        uploadSpeed = json.optLong("uploadSpeed", 0L).coerceAtLeast(0L),
        downloaded = json.optLong("downloaded", 0L).coerceAtLeast(0L),
        total = json.optLong("total", 0L).coerceAtLeast(0L),
        remaining = json.optLong("remaining", 0L).coerceAtLeast(0L),
        historyTodayBytes = json.optLong("historyTodayBytes", 0L).coerceAtLeast(0L),
        historyTotalBytes = json.optLong("historyTotalBytes", 0L).coerceAtLeast(0L),
        historyTasks = json.optLong("historyTasks", 0L).coerceAtLeast(0L),
        speedLimitEnabled = json.optBoolean("speedLimitEnabled", false),
        speedScheduleEnabled = json.optBoolean("speedScheduleEnabled", false),
        shutdownWhenComplete = json.optBoolean("shutdownWhenComplete", false),
        downloadLimit = json.optString("downloadLimit", "0").ifBlank { "0" },
        uploadLimit = json.optString("uploadLimit", "0").ifBlank { "0" },
        lanPeers = lanPeers,
        tasks = tasks,
        fresh = fresh,
      )
    }.getOrNull()
  }

  /** JSON consumed by the overlay WebView (assets/overlay/overlay.js). */
  private fun currentStatusJson(): String {
    val status = lastStatus
    val json = JSONObject()
    json.put("version", 4)
    json.put("locale", Locale.getDefault().toLanguageTag())
    json.put("panelScale", readPanelScale(this).toDouble())
    json.put("accent", readThemeAccent(this))
    json.put("palette", JSONObject(readThemePalette(this)))
    json.put("options", JSONObject(optionsJson(this)))
    if (status == null) {
      json.put("downloadSpeed", 0L)
      json.put("uploadSpeed", 0L)
      json.put("active", false)
      json.put("paused", false)
      json.put("count", 0)
      json.put("progress", 0)
      json.put("downloaded", 0L)
      json.put("total", 0L)
      json.put("remaining", 0L)
      json.put("historyTodayBytes", 0L)
      json.put("historyTotalBytes", 0L)
      json.put("historyTasks", 0L)
      json.put("speedLimitEnabled", false)
      json.put("speedScheduleEnabled", false)
      json.put("shutdownWhenComplete", false)
      json.put("downloadLimit", "0")
      json.put("uploadLimit", "0")
      json.put("lanPeers", JSONArray())
      json.put("tasks", JSONArray())
      return json.toString()
    }
    json.put("downloadSpeed", status.speed)
    json.put("uploadSpeed", status.uploadSpeed)
    json.put("active", status.active)
    json.put("paused", status.paused)
    json.put("count", status.count)
    json.put("progress", status.progress)
    json.put("downloaded", status.downloaded)
    json.put("total", status.total)
    json.put("remaining", status.remaining)
    json.put("historyTodayBytes", status.historyTodayBytes)
    json.put("historyTotalBytes", status.historyTotalBytes)
    json.put("historyTasks", status.historyTasks)
    json.put("activeCount", status.activeCount)
    json.put("waitingCount", status.waitingCount)
    json.put("speedLimitEnabled", status.speedLimitEnabled)
    json.put("speedScheduleEnabled", status.speedScheduleEnabled)
    json.put("shutdownWhenComplete", status.shutdownWhenComplete)
    json.put("downloadLimit", status.downloadLimit)
    json.put("uploadLimit", status.uploadLimit)
    val lanPeers = JSONArray()
    status.lanPeers.take(5).forEach { peer ->
      lanPeers.put(
        JSONObject().apply {
          put("id", peer.id)
          put("name", peer.name)
          put("downloadSpeed", peer.downloadSpeed)
          put("activeTasks", peer.activeTasks)
        },
      )
    }
    json.put("lanPeers", lanPeers)
    val tasks = JSONArray()
    status.tasks.take(5).forEach { task ->
      tasks.put(
        JSONObject().apply {
          put("gid", task.gid)
          put("name", task.name)
          put("status", task.status)
          put("progress", task.progress)
          put("speed", task.speed)
          put("completed", task.completed)
          put("total", task.total)
          put("remaining", task.remaining)
          put("eta", task.eta)
        },
      )
    }
    json.put("tasks", tasks)
    return json.toString()
  }

  private fun commandFromOverlay(action: String, gids: List<String>): Boolean {
    val normalized = action.trim().lowercase(Locale.US)
    if (normalized != "pause" && normalized != "resume") return false
    val known = lastStatus?.tasks?.map { it.gid }?.toSet().orEmpty()
    val allowed = gids.filter { it in known }
    if (gids.isNotEmpty() && allowed.isEmpty()) return false
    sendCommand(normalized, allowed)
    return true
  }

  private fun commandActionFromOverlay(action: String, payloadRaw: String): Boolean {
    val normalized = action.trim().lowercase(Locale.US)
    val allowedActions = setOf("toggle_limit", "set_limit", "toggle_schedule", "toggle_shutdown", "restart_engine")
    if (normalized !in allowedActions) return false
    val extra = JSONObject().put("action", normalized)
    if (normalized == "set_limit" && payloadRaw.isNotBlank()) {
      runCatching { JSONObject(payloadRaw) }.getOrNull()?.let { obj ->
        val dl = obj.optString("downloadLimit", "").trim()
        val ul = obj.optString("uploadLimit", "").trim()
        if (dl.isNotEmpty() && LIMIT_VALUE.matches(dl)) extra.put("downloadLimit", dl)
        if (ul.isNotEmpty() && LIMIT_VALUE.matches(ul)) extra.put("uploadLimit", ul)
      }
    }
    writeCommandJson(extra)
    return true
  }

  private data class OrbLanPeer(
    val id: String,
    val name: String,
    val downloadSpeed: Long,
    val activeTasks: Int,
  )

  private data class OrbTask(
    val gid: String,
    val name: String,
    val status: String,
    val progress: Int,
    val speed: Long,
    val completed: Long,
    val total: Long,
    val remaining: Long,
    val eta: Long,
  )

  private data class OrbStatus(
    val visible: Boolean,
    val active: Boolean,
    val paused: Boolean,
    val count: Int,
    val activeCount: Int,
    val waitingCount: Int,
    val progress: Int,
    val speed: Long,
    val uploadSpeed: Long,
    val downloaded: Long,
    val total: Long,
    val remaining: Long,
    val historyTodayBytes: Long,
    val historyTotalBytes: Long,
    val historyTasks: Long,
    val speedLimitEnabled: Boolean,
    val speedScheduleEnabled: Boolean,
    val shutdownWhenComplete: Boolean,
    val downloadLimit: String,
    val uploadLimit: String,
    val lanPeers: List<OrbLanPeer>,
    val tasks: List<OrbTask>,
    val fresh: Boolean,
  )

  private data class OrbOptions(
    val showSession: Boolean = true,
    val showCounts: Boolean = true,
    val showConnectionQuality: Boolean = true,
    val showCurrent: Boolean = true,
    val showHistory: Boolean = true,
    val showTaskList: Boolean = true,
    val showQuickActions: Boolean = true,
    val showLanDevices: Boolean = true,
    val showSpeedLimit: Boolean = true,
    val showEngineActions: Boolean = true,
  )

  /** Writes a command request for the Rust pump to drain. */
  private fun sendCommand(action: String, gids: List<String> = emptyList()) {
    val json = JSONObject().put("action", action)
    if (gids.isNotEmpty()) json.put("gids", JSONArray(gids))
    writeCommandJson(json)
  }

  private fun writeCommandJson(json: JSONObject) {
    val path = File(filesDir, COMMAND_FILE)
    val temporary = File(filesDir, "$COMMAND_FILE.tmp")
    runCatching {
      temporary.writeText(json.toString())
      if (!temporary.renameTo(path)) {
        path.writeText(json.toString())
        temporary.delete()
      }
    }
  }

  companion object {
    private const val TAG = "RayloadFloatOrb"
    private const val PREFS = "rayload-float-orb"
    private const val KEY_ENABLED = "enabled"
    private const val STATUS_FILE = "float-orb.json"
    private const val COMMAND_FILE = "float-orb-command.json"
    private const val KEY_OPTIONS = "panel-options"
    private const val KEY_PANEL_SCALE = "panel-scale"
    private const val KEY_SCALE_MIGRATED = "panel-scale-v3"
    private const val KEY_THEME_ACCENT = "theme-accent"
    private const val KEY_THEME_PALETTE = "theme-palette"
    private const val DEFAULT_THEME_ACCENT = "#D9B9FF"
    private const val DEFAULT_PANEL_SCALE = 1.00f
    private const val PANEL_SCALE_MIN = 0.60f
    private const val PANEL_SCALE_MAX = 1.00f
    private const val STATUS_INTERVAL_MS = 1_000L
    private const val STATUS_TTL_MS = 5_000L
    private const val CLOCK_SKEW_TOLERANCE_MS = 5_000L
    private const val MAX_STALE_POLLS = 15
    private val THEME_COLOR = Regex("^#[0-9A-Fa-f]{6}$")
    private val LIMIT_VALUE = Regex("^(0|\\d{1,5}[KMGkmg]?)$")

    /** True when the user enabled the orb; the system grant is checked separately. */
    fun isEnabled(context: Context): Boolean =
      context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(KEY_ENABLED, false)

    /** Panel scale; defaults to 100% and migrates old debug defaults once. */
    fun readPanelScale(context: Context): Float {
      val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
      if (!prefs.getBoolean(KEY_SCALE_MIGRATED, false)) {
        val stored = prefs.getFloat(KEY_PANEL_SCALE, DEFAULT_PANEL_SCALE)
        val migrated = if (stored == 0.75f || stored == 0.85f) DEFAULT_PANEL_SCALE else stored
        prefs.edit()
          .putFloat(KEY_PANEL_SCALE, migrated.coerceIn(PANEL_SCALE_MIN, PANEL_SCALE_MAX))
          .putBoolean(KEY_SCALE_MIGRATED, true)
          .apply()
        return migrated.coerceIn(PANEL_SCALE_MIN, PANEL_SCALE_MAX)
      }
      return prefs.getFloat(KEY_PANEL_SCALE, DEFAULT_PANEL_SCALE)
        .coerceIn(PANEL_SCALE_MIN, PANEL_SCALE_MAX)
    }

    fun setPanelScale(context: Context, scale: Float): Boolean =
      runCatching {
        val value = scale.coerceIn(PANEL_SCALE_MIN, PANEL_SCALE_MAX)
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
          .edit()
          .putFloat(KEY_PANEL_SCALE, value)
          .putBoolean(KEY_SCALE_MIGRATED, true)
          .apply()
        true
      }.getOrDefault(false)

    fun readThemeAccent(context: Context): String {
      val value = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        .getString(KEY_THEME_ACCENT, DEFAULT_THEME_ACCENT)
        .orEmpty()
      return if (THEME_COLOR.matches(value)) value else DEFAULT_THEME_ACCENT
    }

    fun setThemeAccent(context: Context, color: String): Boolean {
      val normalized = color.trim()
      if (!THEME_COLOR.matches(normalized)) return false
      return runCatching {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
          .edit()
          .putString(KEY_THEME_ACCENT, normalized.uppercase(Locale.US))
          .apply()
        true
      }.getOrDefault(false)
    }

    fun readThemePalette(context: Context): String {
      val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        .getString(KEY_THEME_PALETTE, null)
      if (raw.isNullOrBlank()) return "{}"
      return runCatching { JSONObject(raw).toString() }.getOrDefault("{}")
    }

    fun setThemePalette(context: Context, raw: String): Boolean =
      runCatching {
        val source = JSONObject(raw)
        val sanitized = JSONObject()
        val keys = source.keys()
        while (keys.hasNext()) {
          val key = keys.next()
          val value = source.optString(key).trim()
          if (value.isNotEmpty() && value.length <= 64) {
            sanitized.put(key, value)
          }
        }
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
          .edit()
          .putString(KEY_THEME_PALETTE, sanitized.toString())
          .apply()
        true
      }.getOrDefault(false)

    fun optionsJson(context: Context): String = serializeOptions(readOptions(context))

    private fun serializeOptions(options: OrbOptions): String =
      JSONObject()
        .put("showSession", options.showSession)
        .put("showCounts", options.showCounts)
        .put("showConnectionQuality", options.showConnectionQuality)
        .put("showCurrent", options.showCurrent)
        .put("showHistory", options.showHistory)
        .put("showTaskList", options.showTaskList)
        .put("showQuickActions", options.showQuickActions)
        .put("showLanDevices", options.showLanDevices)
        .put("showSpeedLimit", options.showSpeedLimit)
        .put("showEngineActions", options.showEngineActions)
        .toString()

    fun setOptions(context: Context, raw: String): Boolean =
      runCatching {
        val json = JSONObject(raw)
        val options = OrbOptions(
          showSession = json.optBoolean("showSession", true),
          showCounts = json.optBoolean("showCounts", true),
          showConnectionQuality = json.optBoolean("showConnectionQuality", true),
          showCurrent = json.optBoolean("showCurrent", true),
          showHistory = json.optBoolean("showHistory", true),
          showTaskList = json.optBoolean("showTaskList", true),
          showQuickActions = json.optBoolean("showQuickActions", true),
          showLanDevices = json.optBoolean("showLanDevices", true),
          showSpeedLimit = json.optBoolean("showSpeedLimit", true),
          showEngineActions = json.optBoolean("showEngineActions", true),
        )
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
          .edit()
          .putString(KEY_OPTIONS, serializeOptions(options))
          .apply()
        true
      }.getOrDefault(false)

    private fun readOptions(context: Context): OrbOptions {
      val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        .getString(KEY_OPTIONS, null)
      if (raw == null) return OrbOptions()
      return runCatching {
        val json = JSONObject(raw)
        OrbOptions(
          showSession = json.optBoolean("showSession", true),
          showCounts = json.optBoolean("showCounts", true),
          showConnectionQuality = json.optBoolean("showConnectionQuality", true),
          showCurrent = json.optBoolean("showCurrent", true),
          showHistory = json.optBoolean("showHistory", true),
          showTaskList = json.optBoolean("showTaskList", true),
          showQuickActions = json.optBoolean("showQuickActions", true),
          showLanDevices = json.optBoolean("showLanDevices", true),
          showSpeedLimit = json.optBoolean("showSpeedLimit", true),
          showEngineActions = json.optBoolean("showEngineActions", true),
        )
      }.getOrDefault(OrbOptions())
    }

    /** Persists the switch and starts or stops the overlay service immediately. */
    fun setEnabled(context: Context, enabled: Boolean): Boolean {
      context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        .edit()
        .putBoolean(KEY_ENABLED, enabled)
        .apply()
      if (!enabled) {
        context.stopService(Intent(context, FloatOrbService::class.java))
        return false
      }
      if (!Settings.canDrawOverlays(context)) {
        Handler(Looper.getMainLooper()).post { requestOverlayPermission(context) }
        return false
      }
      return startService(context)
    }

    /** Called when the activity resumes, so a grant made in Settings applies at once. */
    fun startIfEnabled(context: Context) {
      if (isEnabled(context) && Settings.canDrawOverlays(context)) startService(context)
    }

    fun requestOverlayPermission(context: Context) {
      val packageUri = Uri.parse("package:${context.packageName}")
      val intent = Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, packageUri).apply {
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      }
      runCatching { context.startActivity(intent) }.onFailure {
        runCatching {
          context.startActivity(
            Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION).apply {
              addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            },
          )
        }
      }
    }

    private fun startService(context: Context): Boolean =
      runCatching {
        context.startService(Intent(context, FloatOrbService::class.java))
        true
      }.getOrDefault(false)

    fun overlayGranted(context: Context): Boolean = Settings.canDrawOverlays(context)

    fun stop(context: Context) {
      context.stopService(Intent(context, FloatOrbService::class.java))
    }
  }
}
