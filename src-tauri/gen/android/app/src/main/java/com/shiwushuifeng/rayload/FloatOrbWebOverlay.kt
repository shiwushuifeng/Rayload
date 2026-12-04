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
  private var dragStartedCollapsed = false
  private var dragSessionActive = false
  private var dragStartX = 0
  private var dragStartWidth = 0
  private var collapsed = false
  private var collapsedSide = 0
  private var fullWidth = 0
  private var expanded = false
  private var savedX = 0
  private var savedY = 0
  private var savedWidth = 0
  private var savedHeight = 0
  private var baseWidth = dp(112f).toInt()
  private var baseHeight = dp(46f).toInt()

  fun show(): Boolean {
    if (webView != null) return true
    if (!Settings.canDrawOverlays(context)) return false

    val (screenWidth, screenHeight) = screenSize()
    val width = baseWidth
    val height = baseHeight
    val initialX = (screenWidth - width - dp(16f).toInt()).coerceAtLeast(0)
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
    collapsed = false
    collapsedSide = 0
    fullWidth = 0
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
      val anchorWidth = if (savedWidth > 0) savedWidth else baseWidth
      val anchorHeight = if (savedHeight > 0) savedHeight else baseHeight
      savedX = savedX.coerceIn(0, (screenWidth - anchorWidth).coerceAtLeast(0))
      savedY = savedY.coerceIn(0, (screenHeight - anchorHeight).coerceAtLeast(0))
      layout.width = screenWidth
      layout.height = screenHeight
      layout.x = 0
      layout.y = 0
      runCatching { windowManager.updateViewLayout(view, layout) }
      sendAnchor(view, screenWidth, screenHeight)
      return
    }
    if (collapsed) {
      layout.width = dp(100f).toInt()
      layout.height = baseHeight
      layout.x = if (collapsedSide < 0) 0 else (screenWidth - layout.width).coerceAtLeast(0)
      layout.y = layout.y.coerceIn(0, (screenHeight - layout.height).coerceAtLeast(0))
    } else {
      layout.x = layout.x.coerceIn(0, (screenWidth - layout.width).coerceAtLeast(0))
      layout.y = layout.y.coerceIn(0, (screenHeight - layout.height).coerceAtLeast(0))
    }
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
    if (expanded || collapsed) return
    val view = webView ?: return
    val layout = params ?: return
    val (screenWidth, screenHeight) = screenSize()
    val width = (widthCss * density).toInt().coerceIn(dp(112f).toInt(), screenWidth)
    val height = (heightCss * density).toInt().coerceIn(dp(46f).toInt(), screenHeight)
    if (width == layout.width && height == layout.height) return
    val right = layout.x + layout.width
    layout.width = width
    layout.height = height
    layout.x = (right - width).coerceIn(0, (screenWidth - width).coerceAtLeast(0))
    layout.y = layout.y.coerceIn(0, (screenHeight - height).coerceAtLeast(0))
    baseWidth = width
    baseHeight = height
    runCatching { windowManager.updateViewLayout(view, layout) }
    updateGestureExclusion(view, width, height)
  }

  private fun setExpanded(value: Boolean) {
    if (expanded == value) return
    val view = webView ?: return
    val layout = params ?: return
    val (screenWidth, screenHeight) = screenSize()
    if (value) {
      savedX = layout.x
      savedY = layout.y
      savedWidth = layout.width
      savedHeight = layout.height
      layout.width = screenWidth
      layout.height = screenHeight
      layout.x = 0
      layout.y = 0
    } else {
      layout.width = if (savedWidth > 0) savedWidth else baseWidth
      layout.height = if (savedHeight > 0) savedHeight else baseHeight
      layout.x = savedX.coerceIn(0, (screenWidth - layout.width).coerceAtLeast(0))
      layout.y = savedY.coerceIn(0, (screenHeight - layout.height).coerceAtLeast(0))
    }
    expanded = value
    runCatching { windowManager.updateViewLayout(view, layout) }
    if (value) {
      updateGestureExclusion(view, 0, 0)
      sendAnchor(view, screenWidth, screenHeight)
    } else {
      updateGestureExclusion(view, layout.width, layout.height)
    }
  }

  private fun sendAnchor(view: WebView, screenWidth: Int, screenHeight: Int) {
    val anchorWidth = if (savedWidth > 0) savedWidth else baseWidth
    val anchorHeight = if (savedHeight > 0) savedHeight else baseHeight
    val anchor =
      """{"x":${savedX / density},"y":${savedY / density},"w":${anchorWidth / density},"h":${anchorHeight / density},"screenW":${screenWidth / density},"screenH":${screenHeight / density}}"""
    view.post {
      view.evaluateJavascript(
        "window.__rayloadSetAnchor && window.__rayloadSetAnchor($anchor)",
        null,
      )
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
    val edge = dp(2f).toInt()
    dragSessionActive = true
    dragOutward = 0
    dragStartX = layout.x
    dragStartWidth = layout.width
    dragStartedCollapsed = collapsed
    dragStartedAtEdge = collapsed ||
      dragStartX <= edge ||
      dragStartX + dragStartWidth >= screenWidth - edge
  }

  private fun dragBy(dxCss: Float, dyCss: Float) {
    if (expanded || hiddenToEdge) return
    val view = webView ?: return
    val layout = params ?: return
    if (!dragSessionActive) beginDrag()
    val (screenWidth, screenHeight) = screenSize()
    val dx = (dxCss * density).toInt()
    if (collapsed) {
      val outward = (collapsedSide < 0 && dx < 0) || (collapsedSide > 0 && dx > 0)
      if (outward) {
        dragOutward += abs(dx)
        return
      }
      expandCollapsed()
    }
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
    val startedCollapsed = dragStartedCollapsed
    val wasCollapsed = collapsed
    dragOutward = 0
    dragSessionActive = false
    dragStartedAtEdge = false
    dragStartedCollapsed = false
    if (startedCollapsed && wasCollapsed && outward >= dp(24f).toInt()) {
      hideToEdge(collapsedSide)
      return
    }
    if (wasCollapsed) return
    if (side != 0) {
      collapseToEdge(side)
    } else {
      snapToEdge()
    }
  }

  private fun collapseToEdge(side: Int) {
    if (expanded || hiddenToEdge) return
    val view = webView ?: return
    val layout = params ?: return
    val (screenWidth, _) = screenSize()
    if (!collapsed) {
      fullWidth = if (layout.width > 0) layout.width else baseWidth
      collapsed = true
    }
    collapsedSide = side
    val width = dp(100f).toInt()
    layout.width = width
    layout.height = baseHeight
    layout.x = if (side < 0) 0 else (screenWidth - width).coerceAtLeast(0)
    runCatching { windowManager.updateViewLayout(view, layout) }
    updateGestureExclusion(view, width, baseHeight)
    view.post {
      view.evaluateJavascript(
        "window.__rayloadSetCollapsed && window.__rayloadSetCollapsed(true,'${if (side < 0) "left" else "right"}')",
        null,
      )
    }
  }

  private fun expandCollapsed() {
    if (!collapsed) return
    val view = webView ?: return
    val layout = params ?: return
    val (screenWidth, _) = screenSize()
    val width = if (fullWidth > 0) fullWidth else baseWidth
    layout.width = width
    layout.x = if (collapsedSide < 0) 0 else (screenWidth - width).coerceAtLeast(0)
    collapsed = false
    runCatching { windowManager.updateViewLayout(view, layout) }
    updateGestureExclusion(view, width, layout.height)
    view.post {
      view.evaluateJavascript(
        "window.__rayloadSetCollapsed && window.__rayloadSetCollapsed(false,'left')",
        null,
      )
    }
  }

  /**
   * Collapses the capsule into a small edge handle. The WebView is detached but
   * kept alive so restoring does not reload the page or lose the current state.
   */
  private fun hideToEdge(side: Int) {
    if (hiddenToEdge) return
    val view = webView ?: return
    val layout = params ?: return
    collapse()
    val actualSide = if (collapsed && collapsedSide != 0) collapsedSide else side
    hiddenY = layout.y
    hiddenSide = actualSide
    hiddenToEdge = true
    collapsed = false
    collapsedSide = 0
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
    val y = (hiddenY + baseHeight / 2 - touchHeight / 2)
      .coerceIn(0, (screenHeight - touchHeight).coerceAtLeast(0))
    val pill = View(context).apply {
      background = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = dp(4f)
        val accent = runCatching { Color.parseColor(FloatOrbService.readThemeAccent(context)) }
          .getOrDefault(Color.parseColor("#9E74D5"))
        setColor(Color.argb(0xCC, Color.red(accent), Color.green(accent), Color.blue(accent)))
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
    layout.y = (hiddenY + baseHeight / 2 - layout.height / 2)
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
    val width = if (fullWidth > 0) fullWidth else baseWidth
    val height = baseHeight
    val inset = dp(12f).toInt()
    layout.width = width
    layout.height = height
    layout.x = if (hiddenSide < 0) inset else (screenWidth - width - inset).coerceAtLeast(0)
    layout.y = hiddenY.coerceIn(0, (screenHeight - height).coerceAtLeast(0))
    hiddenToEdge = false
    hiddenSide = 0
    collapsed = false
    collapsedSide = 0
    fullWidth = 0
    dragSessionActive = false
    runCatching { view.onResume() }
    runCatching {
      if (view.parent == null) windowManager.addView(view, layout) else windowManager.updateViewLayout(view, layout)
    }
    updateGestureExclusion(view, width, height)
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
