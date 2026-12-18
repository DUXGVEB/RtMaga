package com.rtmaga.reader

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.annotation.Keep
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileOutputStream
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import java.util.concurrent.locks.ReentrantLock

@Keep
@InvokeArg
class StartExtractArgs {
  var sessionId: String = ""
  var url: String = ""
  var mode: String = "xhr_or_dom"
  var userAgent: String = ""
  var referer: String? = null
  var cookies: String? = null
  var proxyUrl: String? = null
  var canvasSelector: String? = null
  var timeoutMs: Long = 48_000L
  var stagingDir: String = ""
  var hookEnabled: Boolean = false
  var noCache: Boolean = false
  var slowScroll: Boolean = false
  var stabilityWaitMs: Long = 250L
}

@Keep
@InvokeArg
class PollExtractArgs {
  var sessionId: String = ""
  var waitMs: Long = 350L
}

@Keep
@InvokeArg
class CancelExtractArgs {
  var sessionId: String = ""
}

@Keep
@InvokeArg
class InteractiveSessionArgs {
  var url: String = ""
  var userAgent: String = ""
  var cookies: String? = null
  var proxyUrl: String? = null
}

@Keep
@InvokeArg
class WebOpenArgs {
  var sessionId: String = ""
  var url: String = ""
  var userAgent: String = ""
}

@Keep
@InvokeArg
class WebEvalArgs {
  var sessionId: String = ""
  var script: String = ""
  var isAsync: Boolean = false
}

@Keep
@InvokeArg
class WebCloseArgs {
  var sessionId: String = ""
}

/**
 * Ephemeral, mutex-locked (max 1) Android Offscreen WebView Tier 3 bridge.
 *
 * Guarantees:
 * - Pure Rust HTTP remains default; this plugin only activates when Tiers 0-2 fail or Canvas/scramble is detected.
 * - Strictly 1 offscreen WebView alive app-wide (`sessionLock`).
 * - Attached to `android.R.id.content` at index 0 with real viewport bounds (1080x1920),
 *   `View.INVISIBLE`, `alpha = 0f`, non-touchable/non-focusable (NEVER `View.GONE` or `0x0`).
 * - Blocks ads, trackers, fonts, video/audio, third-party CSS, and non-public SSRF targets in `shouldInterceptRequest`.
 * - Lightweight JS hook on `window.fetch` / `XMLHttpRequest` -> `@JavascriptInterface`.
 * - Sliding-window canvas extraction using `canvas.toBlob('image/webp', 0.92)` (NO `toDataURL`)
 *   transferred via `WebMessageCompat(TYPE_ARRAY_BUFFER)` straight to disk staging files.
 * - Deterministic teardown (`stopLoading` -> remove interfaces/listeners -> `loadUrl("about:blank")`
 *   -> `removeView` -> `destroy`). NEVER calls `clearCache(false)` or `clearCache(true)`.
 */
@Keep
@TauriPlugin
class OffscreenWebViewPlugin(private val activity: Activity) : Plugin(activity) {
  private class SessionHandle(
    val sessionId: String,
    val pageOrigin: String,
    val stagingDir: File,
    val mode: String,
    val canvasSelector: String?,
    val hookEnabled: Boolean = false,
    val slowScroll: Boolean = false,
    val stabilityWaitMs: Long = 250L,
    val createdAtMs: Long = System.currentTimeMillis(),
    val events: LinkedBlockingQueue<JSONObject> = LinkedBlockingQueue(256),
    val finished: AtomicBoolean = AtomicBoolean(false),
    val canvasStreamed: AtomicInteger = AtomicInteger(0),
    val nextEmittedIndex: AtomicInteger = AtomicInteger(0),
    val pendingWrites: AtomicInteger = AtomicInteger(0),
    val xhrCount: AtomicInteger = AtomicInteger(0),
    @Volatile var webView: WebView? = null,
    @Volatile var proxyApplied: Boolean = false,
    @Volatile var watchdog: Runnable? = null,
    @Volatile var pendingDriverTask: Runnable? = null,
    @Volatile var extractionStarted: Boolean = false,
    val corsProxyHosts: ConcurrentHashMap.KeySetView<String, Boolean> = ConcurrentHashMap.newKeySet(),
    val capturedImageUrls: MutableList<String> = java.util.Collections.synchronizedList(mutableListOf()),
  )

  companion object {
    private const val VIEWPORT_WIDTH_PX = 1080
    private const val VIEWPORT_HEIGHT_PX = 1920
    private const val MAX_XHR_ENTRIES = 24
    private const val MAX_XHR_BYTES = 512 * 1024
    private const val MAX_CANVAS_BYTES = 16 * 1024 * 1024
    private const val CANVAS_FRAME_HEADER_BYTES = 12
    private const val CANVAS_FRAME_MAGIC = 0x52544D47 // "RTMG"
    private const val JS_BRIDGE_NAME = "RtMagaTier3"
    private const val WEB_MESSAGE_SINK_NAME = "rtmagaCanvasSink"

    private val sessionLock = ReentrantLock()
    private val activeSession = AtomicReference<SessionHandle?>(null)
    private val activeInteractiveDismiss = AtomicReference<(() -> Unit)?>(null)
    private val sessions = ConcurrentHashMap<String, SessionHandle>()
    private val activePlugin = AtomicReference<OffscreenWebViewPlugin?>(null)
    private val mainHandler = Handler(Looper.getMainLooper())
    private val ioExecutor = Executors.newCachedThreadPool { runnable ->
      Thread(runnable, "rtmaga-tier3-webview").apply { isDaemon = true }
    }
    private val canvasWriteExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-tier3-canvas-io").apply { isDaemon = true }
    }

    private val BLOCKED_DOMAINS = listOf(
      "doubleclick.net",
      "googlesyndication.com",
      "google-analytics.com",
      "googletagmanager.com",
      "taboola.com",
      "outbrain.com",
      "facebook.net",
      "connect.facebook.com",
      "disqus.com",
      "hotjar.com",
      "mixpanel.com",
      "sentry.io",
      "mc.yandex.ru",
      "histats.com",
      "mgid.com",
    )

    private val BLOCKED_LABEL_PREFIXES = listOf(
      "adservice.",
      "adserver.",
      "ads.",
      "popads.",
      "popcash.",
      "exoclick.",
      "juicyads.",
      "trafficjunky.",
      "propellerads.",
      "adsterra.",
    )

    private val BLOCKED_EXTENSIONS = listOf(
      ".woff", ".woff2", ".ttf", ".otf", ".eot",
      ".mp4", ".webm", ".m3u8", ".mp3", ".ogg", ".wav", ".avi", ".mov", ".ts",
    )

    /** Safe static hook called from MainActivity.onDestroy / onTrimMemory / onLowMemory. */
    @JvmStatic
    fun abortActiveSession(includeInteractive: Boolean = false) {
      val plugin = activePlugin.get()
      val current = activeSession.get()
      if (plugin != null && current != null) {
        plugin.teardownSession(current, "error", "cancelled", "activity lifecycle teardown")
      }
      if (includeInteractive) {
        activeInteractiveDismiss.getAndSet(null)?.invoke()
      }
    }
  }

  init {
    activePlugin.set(this)
  }

  @Command
  fun startExtract(invoke: Invoke) {
    val args = invoke.parseArgs(StartExtractArgs::class.java)
    if (args.sessionId.isBlank() || args.url.isBlank() || args.stagingDir.isBlank()) {
      invoke.reject("missing required startExtract arguments")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (parsedUri == null || !isPublicHttpUri(parsedUri)) {
      invoke.reject("disallowed or non-public URL")
      return
    }

    // Fail-closed proxy check: if user enabled an in-app proxy, require PROXY_OVERRIDE support.
    val requestedProxy = args.proxyUrl?.trim()?.takeIf { it.isNotEmpty() }
    if (requestedProxy != null && !WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
      invoke.reject("proxy_fail_closed: Android WebView PROXY_OVERRIDE unavailable")
      return
    }

    ioExecutor.execute {
      sessionLock.lock()
      try {
        val nowMs = System.currentTimeMillis()
        sessions.entries.removeIf { (_, s) -> s.finished.get() && (nowMs - s.createdAtMs) > 60_000L }

        val prior = activeSession.get()
        val staging = File(args.stagingDir)
        staging.mkdirs()
        val origin = "${parsedUri.scheme?.lowercase() ?: "https"}://${parsedUri.host?.lowercase() ?: ""}"
        val session = SessionHandle(
          sessionId = args.sessionId,
          pageOrigin = origin,
          stagingDir = staging,
          mode = args.mode,
          canvasSelector = args.canvasSelector?.takeIf { it.isNotBlank() },
          hookEnabled = args.hookEnabled,
          slowScroll = args.slowScroll,
          stabilityWaitMs = args.stabilityWaitMs.coerceIn(100L, 5_000L),
        )
        sessions[session.sessionId] = session
        activeSession.set(session)

        val timeoutMs = args.timeoutMs.coerceIn(5_000L, 48_000L)
        mainHandler.post {
          try {
            if (prior != null) {
              teardownSession(prior, "error", "cancelled", "superseded by newer Tier 3 session")
            }
            launchOffscreenWebView(session, args, requestedProxy, timeoutMs)
            invoke.resolve(JSObject().apply { put("accepted", true) })
          } catch (t: Throwable) {
            teardownSession(session, "error", "webview_crash", t.message ?: "WebView init failed")
            invoke.reject("failed to start offscreen WebView: ${t.message}")
          }
        }
      } finally {
        sessionLock.unlock()
      }
    }
  }

  @Command
  fun pollExtractEvents(invoke: Invoke) {
    val args = invoke.parseArgs(PollExtractArgs::class.java)
    val waitMs = args.waitMs.coerceIn(50L, 1_500L)
    ioExecutor.execute {
      val session = sessions[args.sessionId]
        ?: activeSession.get()?.takeIf { it.sessionId == args.sessionId }
      if (session == null) {
        invoke.resolve(JSObject().apply {
          put("events", JSArray())
          put("done", true)
        })
        return@execute
      }
      val batch = JSArray()
      val first = runCatching { session.events.poll(waitMs, TimeUnit.MILLISECONDS) }.getOrNull()
      if (first != null) {
        batch.put(first)
        while (batch.length() < 16) {
          val next = session.events.poll() ?: break
          batch.put(next)
        }
      }
      val done = session.finished.get() && session.events.isEmpty()
      if (done) {
        sessions.remove(session.sessionId, session)
      }
      invoke.resolve(JSObject().apply {
        put("events", batch)
        put("done", done)
      })
    }
  }

  @Command
  fun cancelExtract(invoke: Invoke) {
    val args = invoke.parseArgs(CancelExtractArgs::class.java)
    ioExecutor.execute {
      val current = activeSession.get()
      if (current != null && (args.sessionId.isBlank() || current.sessionId == args.sessionId)) {
        teardownSession(current, "error", "cancelled", "cancelled by caller")
      }
      invoke.resolve(JSObject().apply { put("cancelled", true) })
    }
  }

  /**
   * Opens a visible in-app fullscreen Android Dialog WebView so the user can manually complete
   * anti-bot verification or sign in to an ordinary account, then syncs domain cookies back to
   * Rust `HttpClient` once the user taps Done.
   */
  @SuppressLint("SetJavaScriptEnabled")
  @Command
  fun openInteractiveSession(invoke: Invoke) {
    val args = invoke.parseArgs(InteractiveSessionArgs::class.java)
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (args.url.isBlank() || parsedUri == null || !isPublicHttpUri(parsedUri)) {
      invoke.reject("disallowed or non-public URL")
      return
    }
    val requestedProxy = args.proxyUrl?.trim()?.takeIf { it.isNotEmpty() }
    if (requestedProxy != null && !WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
      invoke.reject("proxy_fail_closed: Android WebView PROXY_OVERRIDE unavailable")
      return
    }

    mainHandler.post {
      if (activity.isFinishing || activity.isDestroyed) {
        invoke.reject("activity unavailable for interactive verification")
        return@post
      }
      // Close any existing interactive dialog before opening a new one.
      activeInteractiveDismiss.getAndSet(null)?.invoke()

      val resolved = AtomicBoolean(false)
      var proxyApplied = false
      var dialogRef: Dialog? = null
      var webViewRef: WebView? = null
      val hostLabel = parsedUri.host?.lowercase() ?: args.url

      fun finishSession(completed: Boolean) {
        if (!resolved.compareAndSet(false, true)) return
        activeInteractiveDismiss.set(null)
        var finalUrl = args.url
        var mergedCookies = ""
        val wv = webViewRef
        webViewRef = null
        try {
          if (wv != null) {
            finalUrl = wv.url?.takeIf { it.isNotBlank() } ?: args.url
            if (completed) {
              val cm = CookieManager.getInstance()
              runCatching { cm.flush() }
              val cookieMap = LinkedHashMap<String, String>()
              listOf(args.url, finalUrl).distinct().forEach { u ->
                val raw = runCatching { cm.getCookie(u) }.getOrNull().orEmpty()
                raw.split(';').forEach { pair ->
                  val clean = pair.trim()
                  val eq = clean.indexOf('=')
                  if (eq > 0) {
                    cookieMap[clean.substring(0, eq).trim()] = clean
                  }
                }
              }
              mergedCookies = cookieMap.values.joinToString("; ")
            }
            runCatching { wv.stopLoading() }
            runCatching { wv.loadUrl("about:blank") }
            runCatching { (wv.parent as? ViewGroup)?.removeView(wv) }
            // NEVER call clearCache() because WebView cache is process-global.
            runCatching { wv.destroy() }
          }
          if (proxyApplied && WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            proxyApplied = false
            runCatching {
              ProxyController.getInstance().clearProxyOverride({ r -> mainHandler.post(r) }, {})
            }
          }
          runCatching { dialogRef?.dismiss() }
          dialogRef = null
        } finally {
          invoke.resolve(JSObject().apply {
            put("completed", completed)
            put("cancelled", !completed)
            put("finalUrl", finalUrl)
            put("cookiesHeader", mergedCookies)
          })
        }
      }

      try {
        val density = activity.resources.displayMetrics.density.coerceAtLeast(1f)
        val padH = (12 * density).toInt()
        val padV = (8 * density).toInt()

        val root = LinearLayout(activity).apply {
          orientation = LinearLayout.VERTICAL
          setBackgroundColor(Color.parseColor("#111318"))
          layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
          )
        }

        val topBar = LinearLayout(activity).apply {
          orientation = LinearLayout.HORIZONTAL
          gravity = Gravity.CENTER_VERTICAL
          setBackgroundColor(Color.parseColor("#181B22"))
          setPadding(padH, padV, padH, padV)
          layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
          )
        }

        val titleView = TextView(activity).apply {
          text = hostLabel
          setTextColor(Color.WHITE)
          textSize = 14f
          maxLines = 1
          ellipsize = TextUtils.TruncateAt.END
          layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }

        val cancelBtn = Button(activity).apply {
          text = "Cancel"
          isAllCaps = false
          setTextColor(Color.parseColor("#D1D5DB"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener { finishSession(false) }
        }

        val doneBtn = Button(activity).apply {
          text = "Done"
          isAllCaps = false
          setTextColor(Color.WHITE)
          setBackgroundColor(Color.parseColor("#2563EB"))
          setPadding(padH, padV / 2, padH, padV / 2)
          setOnClickListener { finishSession(true) }
        }

        topBar.addView(titleView)
        topBar.addView(cancelBtn)
        topBar.addView(doneBtn)

        val wv = WebView(activity).apply {
          layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            0,
            1f,
          )
          settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            loadsImagesAutomatically = true
            mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            useWideViewPort = true
            loadWithOverviewMode = true
            if (args.userAgent.isNotBlank()) {
              userAgentString = args.userAgent
            }
          }
        }
        webViewRef = wv

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        cm.setAcceptThirdPartyCookies(wv, true)
        args.cookies?.trim()?.takeIf { it.isNotEmpty() }?.let { rawCookie ->
          rawCookie.split(';').forEach { part ->
            val clean = part.trim()
            if (clean.isNotEmpty()) {
              cm.setCookie(args.url, clean)
            }
          }
        }

        wv.webViewClient = object : WebViewClient() {
          override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
            val target = request?.url ?: return true
            return !isPublicHttpUri(target)
          }

          override fun onPageFinished(view: WebView?, url: String?) {
            super.onPageFinished(view, url)
            val currentHost = runCatching { Uri.parse(url).host }.getOrNull()
            if (!currentHost.isNullOrBlank()) {
              titleView.text = currentHost
            }
          }

          override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
            finishSession(false)
            return true
          }
        }

        root.addView(topBar)
        root.addView(wv)

        val dialog = Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen).apply {
          setContentView(root)
          setCancelable(true)
          setCanceledOnTouchOutside(false)
          setOnDismissListener { finishSession(false) }
        }
        dialogRef = dialog
        activeInteractiveDismiss.set {
          mainHandler.post { finishSession(false) }
        }
        dialog.show()

        if (requestedProxy != null) {
          val cfg = ProxyConfig.Builder().addProxyRule(requestedProxy).build()
          ProxyController.getInstance().setProxyOverride(
            cfg,
            { r -> mainHandler.post(r) },
            {
              if (!resolved.get()) {
                proxyApplied = true
                wv.loadUrl(args.url)
              } else {
                runCatching {
                  ProxyController.getInstance().clearProxyOverride({ r -> mainHandler.post(r) }, {})
                }
              }
            },
          )
        } else {
          wv.loadUrl(args.url)
        }
      } catch (t: Throwable) {
        activeInteractiveDismiss.set(null)
        runCatching { webViewRef?.destroy() }
        webViewRef = null
        runCatching { dialogRef?.dismiss() }
        dialogRef = null
        if (resolved.compareAndSet(false, true)) {
          invoke.reject("failed to open interactive session: ${t.message}")
        }
      }
    }
  }

  @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
  private fun launchOffscreenWebView(
    session: SessionHandle,
    args: StartExtractArgs,
    proxyUrl: String?,
    timeoutMs: Long,
  ) {
    val root = activity.findViewById<ViewGroup>(android.R.id.content)
      ?: throw IllegalStateException("Activity content container unavailable")

    val wv = WebView(activity)
    session.webView = wv

    // Real layout bounds (1080x1920), INVISIBLE + alpha=0 + untouchable (NEVER GONE or 0x0).
    wv.layoutParams = FrameLayout.LayoutParams(VIEWPORT_WIDTH_PX, VIEWPORT_HEIGHT_PX)
    wv.visibility = View.INVISIBLE
    wv.alpha = 0f
    wv.isClickable = false
    wv.isFocusable = false
    wv.isFocusableInTouchMode = false
    wv.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    wv.setOnTouchListener { _, _ -> false }

    wv.settings.apply {
      javaScriptEnabled = true
      domStorageEnabled = true
      loadsImagesAutomatically = true
      blockNetworkImage = false
      mediaPlaybackRequiresUserGesture = true
      mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
      // Round 3 alternation uses LOAD_NO_CACHE without ever calling clearCache().
      cacheMode = if (args.noCache) WebSettings.LOAD_NO_CACHE else WebSettings.LOAD_DEFAULT
      if (args.userAgent.isNotBlank()) {
        userAgentString = args.userAgent
      }
    }

    // Seed authorized session cookies for the target URL if provided by Rust HttpClient.
    val cookieHeader = args.cookies?.trim()
    if (!cookieHeader.isNullOrEmpty()) {
      val cm = CookieManager.getInstance()
      cm.setAcceptCookie(true)
      cookieHeader.split(';').forEach { part ->
        val clean = part.trim()
        if (clean.isNotEmpty()) {
          cm.setCookie(args.url, clean)
        }
      }
    }

    // Attach lightweight @JavascriptInterface for fetch/XHR JSON capture and step coordination.
    wv.addJavascriptInterface(Tier3JsBridge(session), JS_BRIDGE_NAME)

    // Attach binary WebMessageCompat listener for zero-base64 canvas.toBlob('image/webp', 0.92) ArrayBuffers.
    if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
      WebViewCompat.addWebMessageListener(
        wv,
        WEB_MESSAGE_SINK_NAME,
        setOf("*"),
      ) { _, message, _, _, _ ->
        handleCanvasWebMessage(session, message)
      }
    }

    // Inject lightweight fetch/XHR hook (plus optional removable canvas API hook when hookEnabled=true).
    val hookScript = buildDocumentStartHookJs(session.sessionId, session.hookEnabled)
    if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
      WebViewCompat.addDocumentStartJavaScript(wv, hookScript, setOf("*"))
    }

    wv.webViewClient = object : WebViewClient() {
      override fun shouldInterceptRequest(
        view: WebView?,
        request: WebResourceRequest?,
      ): WebResourceResponse? {
        val reqUri = request?.url ?: return null
        if (shouldBlockResource(reqUri, session.pageOrigin)) {
          return WebResourceResponse(
            "text/plain",
            "utf-8",
            204,
            "No Content",
            emptyMap(),
            ByteArrayInputStream(ByteArray(0)),
          )
        }
        return null
      }

      override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
        val target = request?.url ?: return true
        // Block SSRF redirects to loopback/private LAN or non-HTTP(S) schemes.
        return !isPublicHttpUri(target)
      }

      override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
        super.onPageStarted(view, url, favicon)
        // Cancel any pending debounced extraction triggered by an earlier redirect/interstitial page.
        session.pendingDriverTask?.let { mainHandler.removeCallbacks(it) }
        session.pendingDriverTask = null
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
          view?.evaluateJavascript(hookScript, null)
        }
      }

      override fun onPageFinished(view: WebView?, url: String?) {
        super.onPageFinished(view, url)
        if (session.finished.get() || session.extractionStarted) return
        val candidateUrl = url?.trim().orEmpty()
        if (candidateUrl.isEmpty() || candidateUrl.equals("about:blank", ignoreCase = true)) {
          return
        }
        session.pendingDriverTask?.let { mainHandler.removeCallbacks(it) }
        val task = Runnable {
          if (session.finished.get() || session.extractionStarted) return@Runnable
          val currentUrl = view?.url?.trim().orEmpty()
          if (currentUrl.isNotEmpty() && !currentUrl.equals(candidateUrl, ignoreCase = true)) {
            return@Runnable
          }
          session.extractionStarted = true
          runExtractionDriver(session, view, candidateUrl)
        }
        session.pendingDriverTask = task
        mainHandler.postDelayed(task, 850L)
      }

      override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
        teardownSession(session, "error", "webview_crash", "WebView renderer process terminated")
        return true
      }
    }

    // Attach behind visible UI so layout, IntersectionObserver, and canvas rasterization execute normally.
    root.addView(wv, 0)

    // Schedule hard watchdog timer (<= 48s inside 50s Rust hard timeout).
    val watchdog = Runnable {
      if (!session.finished.get()) {
        val streamed = session.canvasStreamed.get()
        if (streamed > 0) {
          teardownSession(session, "completed", null, null, partial = true)
        } else {
          teardownSession(session, "error", "timeout", "Tier 3 WebView timed out after ${timeoutMs}ms")
        }
      }
    }
    session.watchdog = watchdog
    mainHandler.postDelayed(watchdog, timeoutMs)

    val headers = mutableMapOf<String, String>()
    args.referer?.takeIf { it.isNotBlank() }?.let { headers["Referer"] = it }

    if (proxyUrl != null) {
      val cfg = ProxyConfig.Builder().addProxyRule(proxyUrl).build()
      ProxyController.getInstance().setProxyOverride(
        cfg,
        { r -> mainHandler.post(r) },
        {
          if (!session.finished.get()) {
            session.proxyApplied = true
            wv.loadUrl(args.url, headers)
          } else {
            runCatching {
              ProxyController.getInstance().clearProxyOverride({ r -> mainHandler.post(r) }, {})
            }
          }
        },
      )
    } else {
      wv.loadUrl(args.url, headers)
    }
  }

  private fun runExtractionDriver(session: SessionHandle, webView: WebView?, finalUrl: String) {
    val wv = webView ?: return
    if (session.finished.get()) return
    val selJson = JSONObject.quote(session.canvasSelector ?: "")
    val modeJson = JSONObject.quote(session.mode)
    val sidJson = JSONObject.quote(session.sessionId)
    val supportsArrayBuffer =
      WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_ARRAY_BUFFER)

    // First probe for canvases; if canvas pages dominate (or mode == canvas_stream), run
    // 1-2 page sliding window using canvas.toBlob('image/webp', 0.92) -> ArrayBuffer WebMessage.
    val driverJs = """
      (async function() {
        try {
          const sid = $sidJson;
          const mode = $modeJson;
          const hintSel = $selJson;
          const hasAbSink = ${if (supportsArrayBuffer) "true" else "false"} && typeof window.$WEB_MESSAGE_SINK_NAME !== 'undefined';
          const findCanvases = () => {
            const pick = (sel) => Array.from(document.querySelectorAll(sel)).filter((c) => {
              const r = c.getBoundingClientRect();
              return Math.max(c.width || 0, r.width || 0) >= 200 && Math.max(c.height || 0, r.height || 0) >= 200;
            });
            let list = hintSel ? pick(hintSel) : [];
            let used = list.length > 0 ? hintSel : 'canvas';
            if (list.length === 0) list = pick('canvas');
            return { list, used };
          };

          const imgsCount = document.querySelectorAll('img').length;
          let probe = findCanvases();
          const shouldCanvas = (mode === 'canvas_stream' || (probe.list.length >= 1 && imgsCount < 3));

          if (shouldCanvas && probe.list.length > 0) {
            const total = Math.min(probe.list.length, 250);
            for (let idx = 0; idx < total; idx++) {
              if (window.__rtmagaCancel) break;
              const c = probe.list[idx];
              if (!c) continue;
              c.scrollIntoView({ block: 'center', behavior: 'instant' });
              for (let t = 0; t < 18; t++) {
                await new Promise(r => setTimeout(r, 110));
                if ((c.width || 0) >= 200 && (c.height || 0) >= 200) break;
              }
              if (!hasAbSink) {
                window.$JS_BRIDGE_NAME.onCanvasTainted(sid, idx, total);
                continue;
              }
              try {
                let blob = await new Promise((resolve, reject) => {
                  try { c.toBlob(b => resolve(b), 'image/webp', 0.92); } catch (e) { reject(e); }
                });
                if (!blob || blob.size < 64) {
                  // Part 7A.2 A1 fallback: try toDataURL when toBlob returns null/empty.
                  try {
                    const dataUrl = c.toDataURL('image/webp', 0.92);
                    if (dataUrl && dataUrl.startsWith('data:image/')) {
                      const b64 = dataUrl.split(',')[1] || '';
                      const bin = atob(b64);
                      const bytes = new Uint8Array(bin.length);
                      for (let k = 0; k < bin.length; k++) bytes[k] = bin.charCodeAt(k);
                      blob = new Blob([bytes], { type: 'image/webp' });
                    }
                  } catch (_) {}
                }
                if (!blob || blob.size < 64) {
                  window.$JS_BRIDGE_NAME.onCanvasTainted(sid, idx, total);
                  continue;
                }
                let raw = await blob.arrayBuffer();
                blob = null;
                const frame = new Uint8Array(12 + raw.byteLength);
                const dv = new DataView(frame.buffer);
                dv.setInt32(0, idx, true);
                dv.setInt32(4, total, true);
                dv.setInt32(8, $CANVAS_FRAME_MAGIC, true);
                frame.set(new Uint8Array(raw), 12);
                raw = null;
                window.$WEB_MESSAGE_SINK_NAME.postMessage(frame.buffer);
              } catch (_) {
                window.$JS_BRIDGE_NAME.onCanvasTainted(sid, idx, total);
              }
            }
            const safeTitle = String(document.title || '').replace(/&/g, '&amp;').replace(/</g, '&lt;');
            const navLinks = Array.from(document.querySelectorAll('a[href], link[rel]'))
              .slice(0, 120)
              .map(el => el.outerHTML)
              .join('')
              .slice(0, 200000);
            const navHtml = '<!doctype html><html><head><title>' + safeTitle + '</title></head><body>' + navLinks + '</body></html>';
            window.$JS_BRIDGE_NAME.onDriverDone(sid, probe.used, navHtml);
            return;
          }

          // Otherwise perform bounded lazy-load scroll and capture rendered HTML snapshot.
          const step = ${if (session.slowScroll) "Math.max(Math.floor((window.innerHeight || 960) * 0.5), 400)" else "Math.max(window.innerHeight || 960, 800)"};
          const scrollDelayMs = ${if (session.slowScroll) "180" else "60"};
          const settleDelayMs = ${session.stabilityWaitMs};
          let y = 0;
          for (let s = 0; s < 40; s++) {
            if (window.__rtmagaCancel) break;
            const h = Math.max(document.body ? document.body.scrollHeight : 0, 1920);
            window.scrollTo(0, y);
            window.dispatchEvent(new Event('scroll'));
            await new Promise(r => setTimeout(r, scrollDelayMs));
            if (y >= Math.min(h, 120000)) break;
            y += step;
          }
          window.scrollTo(0, 0);
          await new Promise(r => setTimeout(r, settleDelayMs));
          const html = document.documentElement ? document.documentElement.outerHTML : '';
          window.$JS_BRIDGE_NAME.onDriverDone(sid, '', html);
        } catch (err) {
          try { window.$JS_BRIDGE_NAME.onDriverError($sidJson, String(err)); } catch (_) {}
        }
      })();
    """.trimIndent()

    wv.evaluateJavascript(driverJs, null)
  }

  private fun handleCanvasWebMessage(session: SessionHandle, message: WebMessageCompat) {
    if (session.finished.get()) return
    if (message.type != WebMessageCompat.TYPE_ARRAY_BUFFER) return
    val frame = message.arrayBuffer
    if (frame.size <= CANVAS_FRAME_HEADER_BYTES || frame.size > MAX_CANVAS_BYTES + CANVAS_FRAME_HEADER_BYTES) {
      return
    }
    val bb = ByteBuffer.wrap(frame, 0, CANVAS_FRAME_HEADER_BYTES).order(ByteOrder.LITTLE_ENDIAN)
    val pageIndex = bb.int
    val totalHint = bb.int
    val magic = bb.int
    if (magic != CANVAS_FRAME_MAGIC || pageIndex < 0) return

    val byteLen = frame.size - CANVAS_FRAME_HEADER_BYTES
    session.pendingWrites.incrementAndGet()
    canvasWriteExecutor.execute {
      var outFile: File? = null
      try {
        if (session.finished.get()) return@execute
        val emittedIdx = session.nextEmittedIndex.getAndIncrement()
        val target = File(session.stagingDir, "p_${emittedIdx}.webp")
        outFile = target
        FileOutputStream(target).use { fos ->
          fos.write(frame, CANVAS_FRAME_HEADER_BYTES, byteLen)
        }
        session.canvasStreamed.incrementAndGet()
        session.events.offer(JSONObject().apply {
          put("kind", "canvas_page")
          put("sessionId", session.sessionId)
          put("pageIndex", emittedIdx)
          put("totalHint", totalHint)
          put("stagedPath", target.absolutePath)
          put("byteLen", byteLen)
          put("mime", "image/webp")
        })
      } catch (_: Throwable) {
        outFile?.delete()
      } finally {
        session.pendingWrites.decrementAndGet()
      }
    }
  }

  private fun captureElementCropFallback(
    session: SessionHandle,
    left: Float,
    top: Float,
    width: Float,
    height: Float,
    dpr: Float,
    totalHint: Int,
  ) {
    if (session.finished.get()) return
    val latch = CountDownLatch(1)
    var capturedBitmap: Bitmap? = null
    mainHandler.post {
      try {
        val wv = session.webView
        if (wv != null && !session.finished.get()) {
          val w = wv.width.coerceIn(1, VIEWPORT_WIDTH_PX)
          val h = wv.height.coerceIn(1, VIEWPORT_HEIGHT_PX)
          val fullBmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
          val canvas = Canvas(fullBmp)
          wv.draw(canvas)
          val scale = if (dpr > 0f) dpr else 1f
          val cx = (left * scale).toInt().coerceIn(0, w - 1)
          val cy = (top * scale).toInt().coerceIn(0, h - 1)
          val cw = (width * scale).toInt().coerceIn(1, w - cx)
          val ch = (height * scale).toInt().coerceIn(1, h - cy)
          capturedBitmap = if (cw < w || ch < h) {
            val cropped = Bitmap.createBitmap(fullBmp, cx, cy, cw, ch)
            fullBmp.recycle()
            cropped
          } else {
            fullBmp
          }
        }
      } catch (_: Throwable) {
        capturedBitmap?.recycle()
        capturedBitmap = null
      } finally {
        latch.countDown()
      }
    }

    runCatching { latch.await(2_500L, TimeUnit.MILLISECONDS) }
    val bmp = capturedBitmap ?: return
    session.pendingWrites.incrementAndGet()
    canvasWriteExecutor.execute {
      var outFile: File? = null
      try {
        if (session.finished.get()) return@execute
        val fmt = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
          Bitmap.CompressFormat.WEBP_LOSSY
        } else {
          @Suppress("DEPRECATION")
          Bitmap.CompressFormat.WEBP
        }
        val tmpFile = File(session.stagingDir, "tainted_${System.nanoTime()}.webp")
        outFile = tmpFile
        FileOutputStream(tmpFile).use { fos ->
          bmp.compress(fmt, 92, fos)
        }
        val len = tmpFile.length()
        if (len >= 64L) {
          val emittedIdx = session.nextEmittedIndex.getAndIncrement()
          val finalFile = File(session.stagingDir, "p_${emittedIdx}.webp")
          val staged = if (tmpFile.renameTo(finalFile)) finalFile else tmpFile
          outFile = staged
          session.canvasStreamed.incrementAndGet()
          session.events.offer(JSONObject().apply {
            put("kind", "canvas_page")
            put("sessionId", session.sessionId)
            put("pageIndex", emittedIdx)
            put("totalHint", totalHint)
            put("stagedPath", staged.absolutePath)
            put("byteLen", len)
            put("mime", "image/webp")
            put("captureKind", "element_screenshot")
          })
        } else {
          tmpFile.delete()
        }
      } catch (_: Throwable) {
        outFile?.delete()
      } finally {
        bmp.recycle()
        session.pendingWrites.decrementAndGet()
      }
    }
  }

  @Keep
  private inner class Tier3JsBridge(private val session: SessionHandle) {
    @JavascriptInterface
    fun onXhrJson(
      sessionId: String,
      url: String,
      method: String,
      status: Int,
      headersJson: String,
      bodyText: String,
    ) {
      if (sessionId != session.sessionId || session.finished.get()) return
      if (session.xhrCount.incrementAndGet() > MAX_XHR_ENTRIES) return
      if (bodyText.length > MAX_XHR_BYTES) return
      val uri = runCatching { Uri.parse(url) }.getOrNull() ?: return
      if (!isPublicHttpUri(uri)) return

      session.events.offer(JSONObject().apply {
        put("kind", "xhr_json")
        put("sessionId", sessionId)
        put("url", url)
        put("method", method)
        put("status", status)
        put("headersJson", headersJson)
        put("bodyText", bodyText)
      })
    }

    @JavascriptInterface
    fun onCanvasTainted(sessionId: String, @Suppress("UNUSED_PARAMETER") pageIndex: Int, totalHint: Int) {
      if (sessionId != session.sessionId || session.finished.get()) return
      captureElementCropFallback(session, 0f, 0f, VIEWPORT_WIDTH_PX.toFloat(), VIEWPORT_HEIGHT_PX.toFloat(), 1f, totalHint)
    }

    @JavascriptInterface
    fun onElementCropCapture(
      sessionId: String,
      left: Float,
      top: Float,
      width: Float,
      height: Float,
      dpr: Float,
      totalHint: Int,
    ) {
      if (sessionId != session.sessionId || session.finished.get()) return
      captureElementCropFallback(session, left, top, width, height, dpr, totalHint)
    }

    @JavascriptInterface
    fun onCanvasDrawTrace(
      sessionId: String,
      eventKind: String,
      srcUrl: String,
      sx: Int,
      sy: Int,
      sw: Int,
      sh: Int,
      dx: Int,
      dy: Int,
      dw: Int,
      dh: Int,
      canvasId: String,
      canvasW: Int,
      canvasH: Int,
    ) {
      if (sessionId != session.sessionId || session.finished.get()) return
      // Part 7A.4: backend-only draw metadata (never sent to frontend; no cookies/page content).
      session.events.offer(JSONObject().apply {
        put("kind", "canvas_trace")
        put("sessionId", sessionId)
        put("event", eventKind)
        put("srcUrl", srcUrl.take(512))
        put("sx", sx); put("sy", sy); put("sw", sw); put("sh", sh)
        put("dx", dx); put("dy", dy); put("dw", dw); put("dh", dh)
        put("canvasId", canvasId.take(64))
        put("canvasW", canvasW); put("canvasH", canvasH)
      })
    }

    @JavascriptInterface
    fun onCanvasCorsNeeded(sessionId: String, hostsJson: String) {
      if (sessionId != session.sessionId || session.finished.get()) return
      runCatching {
        val arr = org.json.JSONArray(hostsJson)
        for (i in 0 until arr.length()) {
          val h = arr.optString(i, "").trim().lowercase()
          if (h.isNotEmpty()) session.corsProxyHosts.add(h)
        }
      }
    }

    @JavascriptInterface
    fun onDriverDone(sessionId: String, canvasSelector: String, html: String) {
      if (sessionId != session.sessionId || session.finished.get()) return
      ioExecutor.execute {
        // Wait for all in-flight asynchronous WebP disk writes to finish before teardown marks finished.
        val drainDeadline = System.currentTimeMillis() + 3_000L
        while (session.pendingWrites.get() > 0 && System.currentTimeMillis() < drainDeadline) {
          runCatching { Thread.sleep(25L) }
        }
        var htmlPath: String? = null
        if (html.isNotEmpty()) {
          val file = File(session.stagingDir, "dom.html")
          runCatching {
            file.writeText(html, Charsets.UTF_8)
            htmlPath = file.absolutePath
          }
        }
        teardownSession(
          session = session,
          eventKind = "completed",
          errorCode = null,
          errorDetail = null,
          htmlPath = htmlPath,
          canvasSelectorDetected = canvasSelector.takeIf { it.isNotBlank() },
          partial = false,
        )
      }
    }

    @JavascriptInterface
    fun onDriverError(sessionId: String, detail: String) {
      if (sessionId != session.sessionId || session.finished.get()) return
      teardownSession(session, "error", "driver_error", detail)
    }
  }

  /**
   * Immediate deterministic teardown on finish, timeout, cancel, crash, or lifecycle trim.
   * Sequence: `stopLoading()` -> remove interfaces/listeners -> `loadUrl("about:blank")`
   * -> `removeView()` -> `destroy()`.
   * NEVER calls `clearCache(false)` or `clearCache(true)`.
   */
  private fun teardownSession(
    session: SessionHandle,
    eventKind: String,
    errorCode: String?,
    errorDetail: String?,
    htmlPath: String? = null,
    canvasSelectorDetected: String? = null,
    partial: Boolean = false,
  ) {
    if (!session.finished.compareAndSet(false, true)) return
    session.watchdog?.let { mainHandler.removeCallbacks(it) }
    session.watchdog = null
    session.pendingDriverTask?.let { mainHandler.removeCallbacks(it) }
    session.pendingDriverTask = null

    val teardownWork = Runnable {
      var finalUrl = ""
      var cookiesHeader = ""
      val wv = session.webView
      session.webView = null
      try {
        if (wv != null) {
          finalUrl = wv.url ?: ""
          if (finalUrl.isNotEmpty()) {
            cookiesHeader = runCatching {
              CookieManager.getInstance().getCookie(finalUrl) ?: ""
            }.getOrDefault("")
          }
          runCatching { wv.evaluateJavascript("window.__rtmagaCancel = true;", null) }
          runCatching { wv.stopLoading() }
          runCatching { wv.removeJavascriptInterface(JS_BRIDGE_NAME) }
          if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            runCatching { WebViewCompat.removeWebMessageListener(wv, WEB_MESSAGE_SINK_NAME) }
          }
          runCatching { wv.loadUrl("about:blank") }
          runCatching { (wv.parent as? ViewGroup)?.removeView(wv) }
          // CRITICAL: NEVER call wv.clearCache(false) or clearCache(true) because WebView cache
          // is process-global and clearing it wipes persistent covers for the main Tauri WebView.
          runCatching { wv.destroy() }
        }
        if (session.proxyApplied && WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
          session.proxyApplied = false
          runCatching {
            ProxyController.getInstance().clearProxyOverride({ r -> mainHandler.post(r) }, {})
          }
        }
      } finally {
        val ev = JSONObject().apply {
          put("kind", eventKind)
          put("sessionId", session.sessionId)
          put("finalUrl", finalUrl)
          put("cookiesHeader", cookiesHeader)
          put("partial", partial)
          put("pageCount", session.canvasStreamed.get())
          if (htmlPath != null) put("htmlPath", htmlPath)
          if (canvasSelectorDetected != null) put("canvasSelector", canvasSelectorDetected)
          if (errorCode != null) put("code", errorCode)
          if (errorDetail != null) put("detail", errorDetail)
        }
        session.events.offer(ev)
        activeSession.compareAndSet(session, null)
      }
    }

    if (Looper.myLooper() == Looper.getMainLooper()) {
      teardownWork.run()
    } else {
      mainHandler.post(teardownWork)
    }
  }

  private fun shouldBlockResource(uri: Uri, pageOrigin: String): Boolean {
    val scheme = uri.scheme?.lowercase() ?: return true
    if (scheme == "data" || scheme == "blob" || scheme == "about") return false
    if (!isPublicHttpUri(uri)) return true

    val host = uri.host?.lowercase() ?: return true
    val domainHit = BLOCKED_DOMAINS.any { d -> host == d || host.endsWith(".$d") }
    val labelHit = BLOCKED_LABEL_PREFIXES.any { p -> host.startsWith(p) || host.contains(".$p") }
    if (domainHit || labelHit) return true

    val path = uri.path?.lowercase() ?: ""
    if (BLOCKED_EXTENSIONS.any { path.endsWith(it) }) return true

    if (path.endsWith(".css")) {
      val origin = "$scheme://$host"
      if (pageOrigin.isNotEmpty() && !origin.equals(pageOrigin, ignoreCase = true)) {
        return true
      }
    }
    return false
  }

  private fun isDisallowedIpv4Octets(o0: Int, o1: Int, o2: Int, o3: Int): Boolean {
    val isCgnat = o0 == 100 && (o1 and 0xC0) == 64
    return o0 == 0 ||
      o0 == 10 ||
      o0 == 127 ||
      (o0 == 169 && o1 == 254) ||
      (o0 == 172 && o1 in 16..31) ||
      (o0 == 192 && o1 == 168) ||
      isCgnat ||
      o0 >= 224 ||
      (o0 == 255 && o1 == 255 && o2 == 255 && o3 == 255)
  }

  private fun isDisallowedInetAddress(addr: InetAddress): Boolean {
    if (addr.isAnyLocalAddress || addr.isLoopbackAddress || addr.isLinkLocalAddress ||
      addr.isSiteLocalAddress || addr.isMulticastAddress
    ) {
      return true
    }
    return when (addr) {
      is Inet4Address -> {
        val b = addr.address
        isDisallowedIpv4Octets(
          b[0].toInt() and 0xFF,
          b[1].toInt() and 0xFF,
          b[2].toInt() and 0xFF,
          b[3].toInt() and 0xFF,
        )
      }
      is Inet6Address -> {
        val b = addr.address
        if (b.size != 16) return true
        val b0 = b[0].toInt() and 0xFF
        val b1 = b[1].toInt() and 0xFF
        val isUla = (b0 and 0xFE) == 0xFC
        val isLinkLocal = b0 == 0xFE && (b1 and 0xC0) == 0x80
        val isV4Mapped = (0 until 10).all { b[it].toInt() == 0 } &&
          (b[10].toInt() and 0xFF) == 0xFF &&
          (b[11].toInt() and 0xFF) == 0xFF
        if (isUla || isLinkLocal) return true
        if (isV4Mapped) {
          return isDisallowedIpv4Octets(
            b[12].toInt() and 0xFF,
            b[13].toInt() and 0xFF,
            b[14].toInt() and 0xFF,
            b[15].toInt() and 0xFF,
          )
        }
        false
      }
      else -> true
    }
  }

  private fun isPublicHttpUri(uri: Uri): Boolean {
    val scheme = uri.scheme?.lowercase() ?: return false
    if (scheme != "http" && scheme != "https") return false
    val rawHost = uri.host?.lowercase()?.trim() ?: return false
    val host = rawHost.removePrefix("[").removeSuffix("]").trimEnd('.')
    if (host.isEmpty() ||
      host == "localhost" ||
      host.endsWith(".localhost") ||
      host.endsWith(".local") ||
      host.endsWith(".internal")
    ) {
      return false
    }
    // Reject single-label intranet hostnames and decimal/hex integer IPv4 encodings (`2130706433`).
    if (!host.contains('.') && !host.contains(':')) {
      return false
    }
    // IPv6 literal check (brackets already stripped; re-wrap for InetAddress without DNS).
    if (host.contains(':')) {
      val addr = runCatching { InetAddress.getByName("[$host]") }.getOrNull() ?: return false
      return !isDisallowedInetAddress(addr)
    }
    // Dotted numeric IPv4 check (rejects shorthand/octal/hex obfuscated IPv4 and checks private ranges).
    val parts = host.split('.')
    val allNumericLike = parts.all { seg ->
      seg.isNotEmpty() && (
        seg.all { it.isDigit() } ||
          (seg.startsWith("0x") && seg.length > 2 && seg.drop(2).all { it.isDigit() || it in 'a'..'f' })
        )
    }
    if (allNumericLike) {
      if (parts.size != 4) return false
      val octets = IntArray(4)
      for (i in 0 until 4) {
        val seg = parts[i]
        // Reject leading-zero octal (`0177`) or hex (`0x7f`) IPv4 forms outright.
        if (seg.startsWith("0x") || (seg.length > 1 && seg.startsWith('0'))) return false
        val v = seg.toIntOrNull() ?: return false
        if (v !in 0..255) return false
        octets[i] = v
      }
      return !isDisallowedIpv4Octets(octets[0], octets[1], octets[2], octets[3])
    }
    return true
  }

  private fun buildDocumentStartHookJs(sessionId: String, hookEnabled: Boolean = false): String {
    val sid = JSONObject.quote(sessionId)
    val canvasHookSnippet = if (!hookEnabled) "" else """
        // Part 7A.4 removable canvas API hook (disabled on IMG pages, zero cookies/storage/DOM content).
        const MAX_TRACE = 2048;
        let traceCount = 0;
        const emitTrace = (ev, src, sx, sy, sw, sh, dx, dy, dw, dh, cv) => {
          if (traceCount >= MAX_TRACE) return;
          traceCount++;
          try {
            const cid = (cv && (cv.id || cv.dataset && cv.dataset.rtId)) || '';
            const cw = cv ? (cv.width || 0) : 0;
            const ch = cv ? (cv.height || 0) : 0;
            window.$JS_BRIDGE_NAME.onCanvasDrawTrace(
              SID, ev, String(src || '').slice(0, 512),
              sx | 0, sy | 0, sw | 0, sh | 0,
              dx | 0, dy | 0, dw | 0, dh | 0,
              String(cid), cw | 0, ch | 0
            );
          } catch (_) {}
        };
        const origDrawImage = CanvasRenderingContext2D && CanvasRenderingContext2D.prototype && CanvasRenderingContext2D.prototype.drawImage;
        if (typeof origDrawImage === 'function') {
          CanvasRenderingContext2D.prototype.drawImage = function(img) {
            try {
              const src = (img && (img.currentSrc || img.src)) || '';
              const iw = (img && (img.naturalWidth || img.width)) || 0;
              const ih = (img && (img.naturalHeight || img.height)) || 0;
              if (arguments.length >= 9) {
                emitTrace('drawImage', src, arguments[1], arguments[2], arguments[3], arguments[4], arguments[5], arguments[6], arguments[7], arguments[8], this.canvas);
              } else if (arguments.length >= 5) {
                emitTrace('drawImage', src, 0, 0, iw, ih, arguments[1], arguments[2], arguments[3], arguments[4], this.canvas);
              } else if (arguments.length >= 3) {
                emitTrace('drawImage', src, 0, 0, iw, ih, arguments[1], arguments[2], iw, ih, this.canvas);
              }
            } catch (_) {}
            return origDrawImage.apply(this, arguments);
          };
        }
        const origGetCtx = HTMLCanvasElement && HTMLCanvasElement.prototype && HTMLCanvasElement.prototype.getContext;
        if (typeof origGetCtx === 'function') {
          HTMLCanvasElement.prototype.getContext = function(type) {
            emitTrace('getContext:' + String(type || ''), '', 0, 0, 0, 0, 0, 0, 0, 0, this);
            return origGetCtx.apply(this, arguments);
          };
        }
        const origCreateObjUrl = URL && URL.createObjectURL;
        if (typeof origCreateObjUrl === 'function') {
          URL.createObjectURL = function(obj) {
            const out = origCreateObjUrl.apply(this, arguments);
            try {
              if (obj && typeof obj.type === 'string' && obj.type.startsWith('image/')) {
                emitTrace('createObjectURL', out, 0, 0, 0, 0, 0, 0, 0, 0, null);
              }
            } catch (_) {}
            return out;
          };
        }
        const origCreateBitmap = window.createImageBitmap;
        if (typeof origCreateBitmap === 'function') {
          window.createImageBitmap = function(src) {
            try {
              const u = (src && (src.currentSrc || src.src)) || '';
              emitTrace('createImageBitmap', u, 0, 0, 0, 0, 0, 0, 0, 0, null);
            } catch (_) {}
            return origCreateBitmap.apply(this, arguments);
          };
        }
    """
    return """
      (function() {
        if (window.__rtmagaAndroidXhrHooked) return;
        window.__rtmagaAndroidXhrHooked = true;
        const SID = $sid;
        $canvasHookSnippet
        const MAX_BYTES = $MAX_XHR_BYTES;
        const stripAuth = (headers) => {
          const out = {};
          if (!headers) return out;
          const deny = /^(cookie|set-cookie|authorization|proxy-authorization|x-api-key|x-auth-token)$/i;
          for (const [k, v] of Object.entries(headers)) {
            if (!k || !v || deny.test(k) || /token|secret|session|password/i.test(k)) continue;
            out[String(k)] = String(v).slice(0, 512);
          }
          return out;
        };
        const emit = (url, method, status, headers, txt) => {
          try {
            if (!txt || txt.length > MAX_BYTES) return;
            const trimmed = txt.trimStart();
            if (!trimmed.startsWith('{') && !trimmed.startsWith('[')) return;
            const abs = new URL(String(url), window.location.href).href;
            window.$JS_BRIDGE_NAME.onXhrJson(
              SID,
              abs,
              String(method || 'GET').toUpperCase(),
              Number(status) || 200,
              JSON.stringify(stripAuth(headers)),
              trimmed
            );
          } catch (_) {}
        };
        const origFetch = window.fetch;
        if (typeof origFetch === 'function') {
          window.fetch = function(input, init) {
            const reqUrl = typeof input === 'string' ? input : (input && input.url) || '';
            const method = (init && init.method) || (input && input.method) || 'GET';
            const reqHeaders = {};
            try {
              if (init && init.headers) {
                if (init.headers instanceof Headers) {
                  init.headers.forEach((v, k) => { reqHeaders[k] = v; });
                } else if (typeof init.headers === 'object') {
                  Object.assign(reqHeaders, init.headers);
                }
              }
            } catch (_) {}
            return origFetch.apply(this, arguments).then((resp) => {
              try {
                const ct = (resp.headers && resp.headers.get('content-type')) || '';
                if (resp.ok && (ct.toLowerCase().includes('json') || ct === '')) {
                  resp.clone().text().then((t) => emit(resp.url || reqUrl, method, resp.status, reqHeaders, t)).catch(() => {});
                }
              } catch (_) {}
              return resp;
            });
          };
        }
        const origOpen = XMLHttpRequest.prototype.open;
        const origSetHeader = XMLHttpRequest.prototype.setRequestHeader;
        const origSend = XMLHttpRequest.prototype.send;
        XMLHttpRequest.prototype.open = function(m, u) {
          this.__rtM = m; this.__rtU = u; this.__rtH = {};
          return origOpen.apply(this, arguments);
        };
        XMLHttpRequest.prototype.setRequestHeader = function(k, v) {
          if (this.__rtH) this.__rtH[k] = v;
          return origSetHeader.apply(this, arguments);
        };
        XMLHttpRequest.prototype.send = function() {
          this.addEventListener('load', () => {
            try {
              if (this.status >= 200 && this.status < 300) {
                const ct = (this.getResponseHeader('content-type') || '').toLowerCase();
                if (ct.includes('json') || ct === '') {
                  if (this.responseType === '' || this.responseType === 'text') {
                    emit(this.responseURL || this.__rtU, this.__rtM, this.status, this.__rtH, this.responseText);
                  } else if (this.responseType === 'json' && this.response != null) {
                    emit(this.responseURL || this.__rtU, this.__rtM, this.status, this.__rtH, JSON.stringify(this.response));
                  }
                }
              }
            } catch (_) {}
          });
          return origSend.apply(this, arguments);
        };
      })();
    """.trimIndent()
  }

  private class SimpleSession(
    val sessionId: String,
    @Volatile var webView: WebView? = null,
    val evalCallbacks: ConcurrentHashMap<String, java.util.concurrent.CompletableFuture<String>> = ConcurrentHashMap()
  )

  private val simpleSessions = ConcurrentHashMap<String, SimpleSession>()
  private val simpleWebPermit = java.util.concurrent.Semaphore(1, true)

  @Command
  fun webOpen(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(WebOpenArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    if (args.sessionId.isBlank() || args.url.isBlank()) {
      invoke.reject("sessionId and url are required")
      return
    }
    ioExecutor.execute {
      simpleWebPermit.acquire()
      var keepPermit = false
      try {
        val loaded = CountDownLatch(1)
        val session = SimpleSession(args.sessionId)
        simpleSessions[args.sessionId] = session
        mainHandler.post {
          try {
            val wv = WebView(activity)
            CookieManager.getInstance().setAcceptCookie(false)
            CookieManager.getInstance().setAcceptThirdPartyCookies(wv, false)
            wv.settings.javaScriptEnabled = true
            wv.settings.domStorageEnabled = true
            wv.settings.userAgentString = args.userAgent
            wv.visibility = View.INVISIBLE
            wv.alpha = 0f
            wv.addJavascriptInterface(object {
              @JavascriptInterface
              fun onSimpleEvalDone(callId: String, value: String?) {
                session.evalCallbacks.remove(callId)?.complete(value ?: "")
              }
            }, "RtMagaSimple")
            wv.webViewClient = object : WebViewClient() {
              override fun onPageFinished(view: WebView?, url: String?) {
                loaded.countDown()
              }
            }
            val root = activity.findViewById<ViewGroup>(android.R.id.content)
            root.addView(wv, 0, ViewGroup.LayoutParams(VIEWPORT_WIDTH_PX, VIEWPORT_HEIGHT_PX))
            session.webView = wv
            wv.loadUrl(args.url)
          } catch (_: Throwable) {
            loaded.countDown()
          }
        }
        loaded.await(15, TimeUnit.SECONDS)
        if (session.webView != null) {
          keepPermit = true
          val res = JSObject()
          res.put("ok", true)
          invoke.resolve(res)
        } else {
          simpleSessions.remove(args.sessionId)
          invoke.reject("webOpen failed")
        }
      } catch (ex: Throwable) {
        simpleSessions.remove(args.sessionId)
        invoke.reject(ex.message ?: ex.toString())
      } finally {
        if (!keepPermit) {
          simpleWebPermit.release()
        }
      }
    }
  }

  @Command
  fun webEval(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(WebEvalArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val session = simpleSessions[args.sessionId]
    val wv = session?.webView
    if (session == null || wv == null) {
      invoke.reject("session not found")
      return
    }
    if (!args.isAsync) {
      val future = java.util.concurrent.CompletableFuture<String>()
      mainHandler.post {
        wv.evaluateJavascript(args.script) { raw ->
          val decoded = try {
            if (raw == null || raw == "null") "" else org.json.JSONTokener(raw).nextValue().toString()
          } catch (_: Throwable) {
            raw ?: ""
          }
          future.complete(decoded)
        }
      }
      ioExecutor.execute {
        try {
          val value = future.get(15, TimeUnit.SECONDS)
          val res = JSObject()
          res.put("value", value)
          invoke.resolve(res)
        } catch (ex: Throwable) {
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } else {
      val callId = java.util.UUID.randomUUID().toString()
      val future = java.util.concurrent.CompletableFuture<String>()
      session.evalCallbacks[callId] = future
      val wrapped = """
        (function(){
          Promise.resolve().then(async function(){
            ${args.script}
          }).then(function(v){
            window.RtMagaSimple.onSimpleEvalDone(${org.json.JSONObject.quote(callId)}, v == null ? "" : String(v));
          }).catch(function(){
            window.RtMagaSimple.onSimpleEvalDone(${org.json.JSONObject.quote(callId)}, "");
          });
        })();
      """.trimIndent()
      mainHandler.post { wv.evaluateJavascript(wrapped, null) }
      ioExecutor.execute {
        try {
          val value = future.get(20, TimeUnit.SECONDS)
          val res = JSObject()
          res.put("value", value)
          invoke.resolve(res)
        } catch (ex: Throwable) {
          session.evalCallbacks.remove(callId)
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    }
  }

  @Command
  fun webClose(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(WebCloseArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val session = simpleSessions.remove(args.sessionId)
    val latch = CountDownLatch(1)
    mainHandler.post {
      try {
        session?.webView?.let { wv ->
          wv.stopLoading()
          wv.removeJavascriptInterface("RtMagaSimple")
          wv.loadUrl("about:blank")
          (wv.parent as? ViewGroup)?.removeView(wv)
          wv.destroy()
        }
        session?.webView = null
      } finally {
        latch.countDown()
      }
    }
    ioExecutor.execute {
      latch.await(5, TimeUnit.SECONDS)
      if (session != null) {
        simpleWebPermit.release()
      }
      val res = JSObject()
      res.put("ok", true)
      invoke.resolve(res)
    }
  }
}
