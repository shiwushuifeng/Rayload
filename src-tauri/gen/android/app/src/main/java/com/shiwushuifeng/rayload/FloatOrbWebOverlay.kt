package com.shiwushuifeng.rayload

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import org.json.JSONArray
import kotlin.math.abs

/**
 * Floating Speedometer overlay rendered by a tiny WebView page.
 *
 * The page mirrors the in-app Speedometer capsule and its second page instead
 * of hand-drawing the widget with Canvas. It is loaded from
 * `assets/overlay/index.html` and talks to the service through the
 * `RayloadOverlay` JavaScript bridge.
 */
class FloatOrbWebOverlay(
  private val context: Context,
  private val windowManager: WindowManager,
  private val callbacks: Callbacks,
) {
  interface Callbacks {
    fun statusJson(): String
    fun command(action: String, gids: List<String>): Boolean
    fun openApp(): Boolean
    fun log(message: String)
  }

  private val handler = Handler(Looper.getMainLooper())
  private val density = context.resources.displayMetrics.density
  private var webView: WebView? = null
  private var params: WindowManager.LayoutParams? = null
  private var handleView: View? = null
  private var handleParams: WindowManager.LayoutParams? = null
  private var hiddenToEdge = false
  private var hiddenSide = 0
  private var hiddenY = 0
  private var dragOutward = 0
  private var dragStartedAtEdge = false
  private var dragSessionActive = false
  private var expanded = false
  private var savedX = 0
  private var savedY = 0
  // 100dp x 44dp solid oval speed pill + 6dp shadow padding on each side.
  private val orbWindowWidth = dp(112f).toInt()
  private val orbWindowHeight = dp(56f).toInt()

  fun show(): Boolean {
    if (webView != null) return true
    if (!Settings.canDrawOverlays(context)) return false

    val (screenWidth, screenHeight) = screenSize()
    val width = orbWindowWidth
    val height = orbWindowHeight
    val initialX = (screenWidth - width - dp(12f).toInt()).coerceAtLeast(0)
    val initialY = ((screenHeight - height) / 2).coerceAtLeast(0)

    val view = createWebView()
    val layout = layoutParams(width, height, initialX, initialY)
    return try {
      windowManager.addView(view, layout)
      updateGestureExclusion(view, width, height)
      webView = view
      params = layout
      true
    } catch (error: SecurityException) {
      callbacks.log("overlay addView security: ${error.message}")
      view.destroy()
      false
    } catch (error: WindowManager.BadTokenException) {
      callbacks.log("overlay addView token: ${error.message}")
      view.destroy()
      false
    }
  }

  fun hide() {
    handler.removeCallbacksAndMessages(null)
    removeHandle()
    val view = webView ?: return
    webView = null
    params = null
    expanded = false
    hiddenToEdge = false
    hiddenSide = 0
    dragOutward = 0
    dragStartedAtEdge = false
    dragSessionActive = false
    runCatching { windowManager.removeView(view) }
    runCatching {
      view.removeJavascriptInterface("RayloadOverlay")
      view.stopLoading()
      view.onPause()
      view.loadUrl("about:blank")
      view.destroy()
    }
  }

  fun collapse() {
    if (expanded) setExpanded(false)
    val view = webView ?: return
    view.post {
      view.evaluateJavascript("window.__rayloadCollapse && window.__rayloadCollapse()", null)
    }
  }

  fun onConfigurationChanged() {
    if (hiddenToEdge) {
      repositionHandle()
      return
    }
    val layout = params ?: return
    val view = webView ?: return
    val (screenWidth, screenHeight) = screenSize()
    if (expanded) {
      savedX = savedX.coerceIn(0, (screenWidth - orbWindowWidth).coerceAtLeast(0))
      savedY = savedY.coerceIn(0, (screenHeight - orbWindowHeight).coerceAtLeast(0))
      layout.width = screenWidth
      layout.height = screenHeight
      layout.x = 0
      layout.y = 0
      runCatching { windowManager.updateViewLayout(view, layout) }
      return
    }
    layout.width = orbWindowWidth
    layout.height = orbWindowHeight
    layout.x = layout.x.coerceIn(0, (screenWidth - layout.width).coerceAtLeast(0))
    layout.y = layout.y.coerceIn(0, (screenHeight - layout.height).coerceAtLeast(0))
    runCatching { windowManager.updateViewLayout(view, layout) }
    updateGestureExclusion(view, layout.width, layout.height)
  }

  @SuppressLint("SetJavaScriptEnabled")
  private fun createWebView(): WebView {
    val view = WebView(context)
    view.setBackgroundColor(Color.TRANSPARENT)
    view.setLayerType(View.LAYER_TYPE_HARDWARE, null)
    view.isVerticalScrollBarEnabled = false
    view.isHorizontalScrollBarEnabled = false
    view.overScrollMode = View.OVER_SCROLL_NEVER
    view.settings.apply {
      javaScriptEnabled = true
      domStorageEnabled = true
      allowFileAccess = false
      allowContentAccess = false
      loadWithOverviewMode = false
      useWideViewPort = false
      builtInZoomControls = false
      displayZoomControls = false
      mediaPlaybackRequiresUserGesture = false
      cacheMode = android.webkit.WebSettings.LOAD_NO_CACHE
    }
    view.webViewClient = object : WebViewClient() {
      override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
        val target = request?.url?.toString().orEmpty()
        return !target.startsWith("file:///android_asset/overlay/")
      }

      override fun onPageFinished(view: WebView?, url: String?) {
        super.onPageFinished(view, url)
        view?.postDelayed({
          view.evaluateJavascript("window.__rayloadReset && window.__rayloadReset()", null)
        }, 100)
      }
    }
    view.addJavascriptInterface(Bridge(), "RayloadOverlay")
    view.loadUrl("file:///android_asset/overlay/index.html")
    return view
  }

  private fun layoutParams(width: Int, height: Int, x: Int, y: Int): WindowManager.LayoutParams =
    WindowManager.LayoutParams(
      width,
      height,
      overlayType(),
      WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
        WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
        WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
      PixelFormat.TRANSLUCENT,
    ).apply {
      gravity = Gravity.TOP or Gravity.START
      this.x = x
      this.y = y
    }

  private fun applySize(widthCss: Float, heightCss: Float) {
    // The circular speed orb uses a fixed square window; ignore dynamic size hints.
    val _unused = widthCss + heightCss
  }

  private fun setExpanded(value: Boolean) {
    if (expanded == value) return
    val view = webView ?: return
    val layout = params ?: return
    val (screenWidth, screenHeight) = screenSize()
    if (value) {
      savedX = layout.x
      savedY = layout.y
      layout.width = screenWidth
      layout.height = screenHeight
      layout.x = 0
      layout.y = 0
    } else {
      layout.width = orbWindowWidth
      layout.height = orbWindowHeight
      layout.x = savedX.coerceIn(0, (screenWidth - layout.width).coerceAtLeast(0))
      layout.y = savedY.coerceIn(0, (screenHeight - layout.height).coerceAtLeast(0))
    }
    expanded = value
    runCatching { windowManager.updateViewLayout(view, layout) }
    if (value) {
      updateGestureExclusion(view, 0, 0)
    } else {
      updateGestureExclusion(view, layout.width, layout.height)
    }
  }

  private fun updateGestureExclusion(view: View, width: Int, height: Int) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
    val rects = if (width > 0 && height > 0) listOf(Rect(0, 0, width, height)) else emptyList()
    view.systemGestureExclusionRects = rects
  }

  private fun snapToEdge() {
    if (expanded) return
    val view = webView ?: return
    val layout = params ?: return
    val (screenWidth, _) = screenSize()
    val threshold = dp(20f).toInt()
    val right = screenWidth - (layout.x + layout.width)
    when {
      layout.x <= threshold -> layout.x = 0
      right <= threshold -> layout.x = (screenWidth - layout.width).coerceAtLeast(0)
      else -> return
    }
    runCatching { windowManager.updateViewLayout(view, layout) }
  }

  private fun beginDrag() {
    if (expanded || hiddenToEdge || dragSessionActive) return
    val layout = params ?: return
    val (screenWidth, _) = screenSize()
    val edge = dp(4f).toInt()
    dragSessionActive = true
    dragOutward = 0
    dragStartedAtEdge =
      layout.x <= edge || layout.x + layout.width >= screenWidth - edge
  }

  private fun dragBy(dxCss: Float, dyCss: Float) {
    if (expanded || hiddenToEdge) return
    val view = webView ?: return
    val layout = params ?: return
    if (!dragSessionActive) beginDrag()
    val (screenWidth, screenHeight) = screenSize()
    val dx = (dxCss * density).toInt()
    val threshold = dp(20f).toInt()
    val atLeft = layout.x <= threshold
    val atRight = layout.x + layout.width >= screenWidth - threshold
    if (dragStartedAtEdge && ((atLeft && dx < 0) || (atRight && dx > 0))) {
      dragOutward += abs(dx)
    } else {
      dragOutward = 0
    }
    layout.x = (layout.x + dx)
      .coerceIn(0, (screenWidth - layout.width).coerceAtLeast(0))
    layout.y = (layout.y + (dyCss * density).toInt())
      .coerceIn(0, (screenHeight - layout.height).coerceAtLeast(0))
    runCatching { windowManager.updateViewLayout(view, layout) }
  }

  private fun finishDrag() {
    if (expanded || hiddenToEdge) return
    val layout = params ?: return
    val (screenWidth, _) = screenSize()
    val threshold = dp(20f).toInt()
    val side = when {
      layout.x <= threshold -> -1
      layout.x + layout.width >= screenWidth - threshold -> 1
      else -> 0
    }
    val outward = dragOutward
    val startedAtEdge = dragStartedAtEdge
    dragOutward = 0
    dragSessionActive = false
    dragStartedAtEdge = false
    if (startedAtEdge && side != 0 && outward >= dp(24f).toInt()) {
      hideToEdge(side)
      return
    }
    snapToEdge()
  }

  /**
   * Collapses the speed orb into a solid edge handle. The WebView is detached
   * and paused so restoring is instant without burning CPU while hidden.
   */
  private fun hideToEdge(side: Int) {
    if (hiddenToEdge) return
    val view = webView ?: return
    val layout = params ?: return
    collapse()
    hiddenY = layout.y
    hiddenSide = side
    hiddenToEdge = true
    runCatching { windowManager.removeView(view) }
    runCatching { view.onPause() }
    showHandle()
  }

  private fun showHandle() {
    removeHandle()
    val (screenWidth, screenHeight) = screenSize()
    val touchWidth = dp(24f).toInt().coerceAtLeast(1)
    val touchHeight = dp(48f).toInt().coerceAtLeast(1)
    val pillWidth = dp(8f).toInt().coerceAtLeast(1)
    val pillHeight = dp(36f).toInt().coerceAtLeast(1)
    val x = if (hiddenSide < 0) 0 else (screenWidth - touchWidth).coerceAtLeast(0)
    val y = (hiddenY + orbWindowHeight / 2 - touchHeight / 2)
      .coerceIn(0, (screenHeight - touchHeight).coerceAtLeast(0))
    val radius = dp(4f)
    val radii = if (hiddenSide < 0) {
      floatArrayOf(0f, 0f, radius, radius, radius, radius, 0f, 0f)
    } else {
      floatArrayOf(radius, radius, 0f, 0f, 0f, 0f, radius, radius)
    }
    val pill = View(context).apply {
      background = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadii = radii
        val accent = runCatching { Color.parseColor(FloatOrbService.readThemeAccent(context)) }
          .getOrDefault(Color.parseColor("#9E74D5"))
        setColor(Color.rgb(Color.red(accent), Color.green(accent), Color.blue(accent)))
      }
    }
    val pillGravity = (if (hiddenSide < 0) Gravity.START else Gravity.END) or Gravity.CENTER_VERTICAL
    val handle = FrameLayout(context).apply {
      contentDescription = "Rayload"
      addView(pill, FrameLayout.LayoutParams(pillWidth, pillHeight, pillGravity))
      setOnClickListener { restoreFromEdge() }
    }
    updateGestureExclusion(handle, touchWidth, touchHeight)
    val layout = layoutParams(touchWidth, touchHeight, x, y)
    try {
      windowManager.addView(handle, layout)
      handleView = handle
      handleParams = layout
    } catch (error: Exception) {
      callbacks.log("edge handle addView failed: ${error.message}")
      hiddenToEdge = false
      hiddenSide = 0
      val view = webView
      val layout = params
      if (view != null && layout != null) {
        runCatching { view.onResume() }
        runCatching { windowManager.addView(view, layout) }
      }
    }
  }

  private fun repositionHandle() {
    val handle = handleView ?: return
    val layout = handleParams ?: return
    val (screenWidth, screenHeight) = screenSize()
    layout.x = if (hiddenSide < 0) 0 else (screenWidth - layout.width).coerceAtLeast(0)
    layout.y = (hiddenY + orbWindowHeight / 2 - layout.height / 2)
      .coerceIn(0, (screenHeight - layout.height).coerceAtLeast(0))
    runCatching { windowManager.updateViewLayout(handle, layout) }
    updateGestureExclusion(handle, layout.width, layout.height)
  }

  private fun removeHandle() {
    val handle = handleView ?: return
    handleView = null
    handleParams = null
    runCatching { windowManager.removeView(handle) }
  }

  private fun restoreFromEdge() {
    if (!hiddenToEdge) return
    val view = webView ?: return
    val layout = params ?: return
    removeHandle()
    val (screenWidth, screenHeight) = screenSize()
    val inset = dp(8f).toInt()
    layout.width = orbWindowWidth
    layout.height = orbWindowHeight
    layout.x = if (hiddenSide < 0) inset else (screenWidth - orbWindowWidth - inset).coerceAtLeast(0)
    layout.y = hiddenY.coerceIn(0, (screenHeight - orbWindowHeight).coerceAtLeast(0))
    hiddenToEdge = false
    hiddenSide = 0
    dragSessionActive = false
    dragStartedAtEdge = false
    runCatching { view.onResume() }
    runCatching {
      if (view.parent == null) windowManager.addView(view, layout) else windowManager.updateViewLayout(view, layout)
    }
    updateGestureExclusion(view, orbWindowWidth, orbWindowHeight)
    view.post {
      view.evaluateJavascript("window.__rayloadRestore && window.__rayloadRestore()", null)
    }
  }

  private fun parseGids(raw: String): List<String> {
    if (raw.isBlank()) return emptyList()
    return runCatching {
      val array = JSONArray(raw)
      buildList {
        for (index in 0 until array.length()) {
          val gid = array.optString(index).trim()
          if (gid.isNotEmpty()) add(gid)
        }
      }
    }.getOrDefault(emptyList())
  }

  private fun overlayType(): Int =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
    } else {
      @Suppress("DEPRECATION")
      WindowManager.LayoutParams.TYPE_PHONE
    }

  private fun screenSize(): Pair<Int, Int> {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      val bounds = windowManager.currentWindowMetrics.bounds
      return bounds.width() to bounds.height()
    }
    val point = android.graphics.Point()
    @Suppress("DEPRECATION")
    windowManager.defaultDisplay.getSize(point)
    return point.x to point.y
  }

  private fun dp(value: Float): Float = value * density

  private inner class Bridge {
    @JavascriptInterface
    fun status(): String = callbacks.statusJson()

    @JavascriptInterface
    fun command(action: String, gidsJson: String): Boolean =
      callbacks.command(action, parseGids(gidsJson))

    @JavascriptInterface
    fun openApp(): Boolean {
      handler.post { callbacks.openApp() }
      return true
    }

    @JavascriptInterface
    fun setExpanded(value: Boolean) {
      handler.post { this@FloatOrbWebOverlay.setExpanded(value) }
    }

    @JavascriptInterface
    fun setSize(widthCss: Float, heightCss: Float) {
      handler.post { applySize(widthCss, heightCss) }
    }

    @JavascriptInterface
    fun dragStart() {
      handler.post { beginDrag() }
    }

    @JavascriptInterface
    fun dragBy(dxCss: Float, dyCss: Float) {
      handler.post { this@FloatOrbWebOverlay.dragBy(dxCss, dyCss) }
    }

    @JavascriptInterface
    fun dragEnd() {
      handler.post { finishDrag() }
    }

    @JavascriptInterface
    fun log(message: String) {
      Log.d(TAG, message)
    }
  }

  companion object {
    private const val TAG = "RayloadOverlay"
  }
}
