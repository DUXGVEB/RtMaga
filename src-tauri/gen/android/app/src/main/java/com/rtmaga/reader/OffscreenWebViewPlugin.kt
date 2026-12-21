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
import android.os.Message
import android.text.TextUtils
import android.util.Base64
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.JavascriptInterface
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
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
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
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
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.URL
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.SecureRandom
import java.util.concurrent.CompletableFuture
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

@Keep
@InvokeArg
class ChallengeSessionArgs {
  var url: String = ""
  var userAgent: String = ""
  var cancelLabel: String = "Cancel"
}

@Keep
@InvokeArg
class ReaderWebViewArgs {
  var url: String = ""
  var userAgent: String = ""
  var mangaId: Long = 0L
  var bookmarked: Boolean = false
  var displayTitle: String = ""
  var closeLabel: String = "Close"
  var bookmarkLabel: String = "Bookmark"
  var bookmarkedLabel: String = "Bookmarked"
  var tryNormalLabel: String = "Normal mode"
}

@Keep
@InvokeArg
class CanvasC1PassArgs {
  var url: String = ""
  var userAgent: String = ""
  var mode: String = "c1"
  var targetIndicesJson: String? = null
  var stagingDir: String = ""
  var settleIntervalMs: Long = 150L
  var settleMaxWaitMs: Long = 3000L
  var blankRetry: Int = 3
  var maxPages: Int = 300
  var maxCaptureSeconds: Long = 120L
}

@Keep
@InvokeArg
class CanvasC2PassArgs {
  var url: String = ""
  var userAgent: String = ""
  var targetIndicesJson: String? = null
  var stagingDir: String = ""
  var settleIntervalMs: Long = 150L
  var settleMaxWaitMs: Long = 3000L
  var blankRetry: Int = 3
  var overlapRatio: Double = 0.1
  var maxSliceHeightPx: Int = 4096
  var maxPages: Int = 300
  var maxCaptureSeconds: Long = 120L
  var backgroundPauseMaxMin: Long = 10L
}

@Keep
@InvokeArg
class Layer4CollectArgs {
  var url: String = ""
  var userAgent: String = ""
  var script: String = ""
  var noGrowthChecks: Int = 3
}

@Keep
@InvokeArg
class CancelCanvasJobArgs {
  var stagingDir: String = ""
}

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
    private const val CANVAS_FRAME_MAGIC = 0x52544D47
    private const val JS_BRIDGE_NAME = "RtMagaTier3"
    private const val WEB_MESSAGE_SINK_NAME = "rtmagaCanvasSink"
    private const val TRANSFER_CHUNK_BYTES = 262_144
    private const val INTERCEPT_FETCH_TIMEOUT_MS = 20_000
    private const val INTERCEPT_MAX_IMAGE_BYTES = 20L * 1024L * 1024L
    private const val MAX_SLICE_HEIGHT_PX = 4096
    private const val PNG_TO_WEBP_THRESHOLD_BYTES = 5 * 1024 * 1024
    private const val OFFSCREEN_WEBVIEW_IDLE_MS = 30_000L
    private const val RENDERER_RESTART_MAX = 1
    private val secureRandom = SecureRandom()

    private val sessionLock = ReentrantLock()
    private val activeSession = AtomicReference<SessionHandle?>(null)
    private val activeInteractiveDismiss = AtomicReference<(() -> Unit)?>(null)
    private val activeChallengeByHost = ConcurrentHashMap<String, CompletableFuture<JSONObject>>()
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

    @JvmStatic
    fun abortActiveSession(includeInteractive: Boolean = false) {
      val plugin = activePlugin.get()
      val current = activeSession.get()
      if (plugin != null && current != null) {
        plugin.teardownSession(current, "error", "cancelled", "activity lifecycle teardown")
      }
      if (includeInteractive) {
        activeInteractiveDismiss.getAndSet(null)?.invoke()
        plugin?.releaseManagedOffscreenWebView(forceDestroy = true)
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
      cacheMode = if (args.noCache) WebSettings.LOAD_NO_CACHE else WebSettings.LOAD_DEFAULT
      if (args.userAgent.isNotBlank()) {
        userAgentString = args.userAgent
      }
    }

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

    wv.addJavascriptInterface(Tier3JsBridge(session), JS_BRIDGE_NAME)

    if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
      WebViewCompat.addWebMessageListener(
        wv,
        WEB_MESSAGE_SINK_NAME,
        setOf("*"),
      ) { _, message, _, _, _ ->
        handleCanvasWebMessage(session, message)
      }
    }

    val hookScript = buildDocumentStartHookJs(session.sessionId)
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
        return !isPublicHttpUri(target)
      }

      override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
        super.onPageStarted(view, url, favicon)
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

    root.addView(wv, 0)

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

  private fun isDebugLoopbackUri(uri: Uri): Boolean {
    if (!BuildConfig.DEBUG) return false
    val scheme = uri.scheme?.lowercase() ?: return false
    if (scheme != "http" && scheme != "https") return false
    val rawHost = uri.host?.lowercase()?.trim() ?: return false
    val host = rawHost.removePrefix("[").removeSuffix("]").trimEnd('.')
    return host == "127.0.0.1" || host == "localhost" || host == "::1"
  }

  private fun buildOrigin(uri: Uri): String {
    val scheme = uri.scheme?.lowercase() ?: "https"
    val host = uri.host?.lowercase().orEmpty()
    val port = uri.port
    val defaultPort = if (scheme == "https") 443 else 80
    return if (port > 0 && port != defaultPort) "$scheme://$host:$port" else "$scheme://$host"
  }

  private fun isPublicHttpUri(uri: Uri): Boolean {
    if (isDebugLoopbackUri(uri)) return true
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
    if (!host.contains('.') && !host.contains(':')) {
      return false
    }
    if (host.contains(':')) {
      val addr = runCatching { InetAddress.getByName("[$host]") }.getOrNull() ?: return false
      return !isDisallowedInetAddress(addr)
    }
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
        if (seg.startsWith("0x") || (seg.length > 1 && seg.startsWith('0'))) return false
        val v = seg.toIntOrNull() ?: return false
        if (v !in 0..255) return false
        octets[i] = v
      }
      return !isDisallowedIpv4Octets(octets[0], octets[1], octets[2], octets[3])
    }
    return true
  }

  private fun buildDocumentStartHookJs(sessionId: String): String {
    val sid = JSONObject.quote(sessionId)
    return """
      (function() {
        if (window.__rtmagaAndroidXhrHooked) return;
        window.__rtmagaAndroidXhrHooked = true;
        const SID = $sid;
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
    @Volatile var mainFrameError: String? = null,
    val evalCallbacks: ConcurrentHashMap<String, CompletableFuture<String>> = ConcurrentHashMap()
  )

  private val simpleSessions = ConcurrentHashMap<String, SimpleSession>()
  private val simpleWebPermit = java.util.concurrent.Semaphore(1, true)

  private fun buildSimpleJsonCaptureHookJs(): String {
    return """
      (function(){
        if (window.__rtmagaCapJsonHooked) return;
        window.__rtmagaCapJsonHooked = true;
        window.__rtmagaCapJson = [];
        const seen = new Set();
        const push = (u, t) => {
          try {
            if (!t || t.length < 16 || t.length > 262144) return;
            const tr = t.trimStart();
            if (!tr.startsWith('{') && !tr.startsWith('[')) return;
            const abs = new URL(String(u || ''), window.location.href).href;
            const key = abs + ':' + tr.length;
            if (seen.has(key) || window.__rtmagaCapJson.length >= 24) return;
            seen.add(key);
            window.__rtmagaCapJson.push({ url: abs, body: tr });
          } catch (_) {}
        };
        const origFetch = window.fetch;
        if (typeof origFetch === 'function') {
          window.fetch = function(input) {
            const reqUrl = typeof input === 'string' ? input : (input && input.url) || '';
            return origFetch.apply(this, arguments).then((resp) => {
              try {
                const ct = ((resp.headers && resp.headers.get('content-type')) || '').toLowerCase();
                if (resp.ok && (ct.includes('json') || ct === '')) {
                  resp.clone().text().then((t) => push(resp.url || reqUrl, t)).catch(() => {});
                }
              } catch (_) {}
              return resp;
            });
          };
        }
        const origOpen = XMLHttpRequest.prototype.open;
        const origSend = XMLHttpRequest.prototype.send;
        XMLHttpRequest.prototype.open = function(m, u) {
          this.__rtSimpleU = u;
          return origOpen.apply(this, arguments);
        };
        XMLHttpRequest.prototype.send = function() {
          this.addEventListener('load', () => {
            try {
              if (this.status >= 200 && this.status < 300) {
                const ct = (this.getResponseHeader('content-type') || '').toLowerCase();
                if (ct.includes('json') || ct === '') {
                  if (this.responseType === '' || this.responseType === 'text') {
                    push(this.responseURL || this.__rtSimpleU, this.responseText);
                  } else if (this.responseType === 'json' && this.response != null) {
                    push(this.responseURL || this.__rtSimpleU, JSON.stringify(this.response));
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

  private fun buildChallengeHelperJs(): String {
    return """
      (function(){
        try {
          const cookieRx = /^(accept|agree|allow|ok|continue|got it|i accept|accept all|allow all|đồng ý|chấp nhận|同意|承諾|동의|ยอมรับ)$/i;
          for (const el of document.querySelectorAll('button,a,[role="button"]')) {
            const box = el.closest('[id*="cookie" i],[class*="cookie" i],[id*="consent" i],[class*="consent" i],[id*="gdpr" i],[class*="gdpr" i],[id*="privacy" i],[class*="cmp" i]');
            if (!box) continue;
            const txt = (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
            if (!txt || txt.length > 28 || !cookieRx.test(txt)) continue;
            const r = el.getBoundingClientRect();
            if (r.width > 10 && r.height > 10) {
              try { el.click(); } catch (_) {}
              break;
            }
          }
          const target = document.querySelector('.cf-turnstile,#turnstile-wrapper,#challenge-stage,.g-recaptcha,.h-captcha,#px-captcha,iframe[src*="turnstile"],iframe[src*="challenge"],iframe[src*="recaptcha"],iframe[src*="hcaptcha"],iframe[src*="captcha"]');
          if (target && typeof target.scrollIntoView === 'function') {
            target.scrollIntoView({ behavior: 'smooth', block: 'center' });
          }
        } catch (_) {}
      })();
    """.trimIndent()
  }

  private fun buildChallengeProbeJs(): String {
    return """
      (function(){
        try {
          const html = (document.documentElement && document.documentElement.innerHTML || '').toLowerCase();
          const title = (document.title || '').toLowerCase();
          const hasMarker =
            !!document.querySelector('.cf-turnstile,#challenge-running,#challenge-stage,#challenge-form,.h-captcha,#px-captcha,iframe[src*="challenge-platform"],iframe[src*="turnstile"]') ||
            title.includes('just a moment') ||
            title.includes('attention required') ||
            html.includes('_cf_chl_opt') ||
            html.includes('checking your browser before accessing') ||
            html.includes('verify you are human') ||
            html.includes('captcha-delivery') ||
            html.includes('dd-captcha') ||
            !!document.querySelector('#nc_wrapper,.baxia-dialog,.nc-container');
          const textLen = ((document.body && document.body.innerText) || '').trim().length;
          let media = 0;
          for (const im of document.querySelectorAll('img')) {
            const r = im.getBoundingClientRect();
            if (Math.max(im.naturalWidth || 0, r.width || 0) >= 180 && Math.max(im.naturalHeight || 0, r.height || 0) >= 180) {
              media++;
              break;
            }
          }
          if (media === 0) {
            for (const cv of document.querySelectorAll('canvas')) {
              const r = cv.getBoundingClientRect();
              if (Math.max(cv.width || 0, r.width || 0) >= 180 && Math.max(cv.height || 0, r.height || 0) >= 180) {
                media++;
                break;
              }
            }
          }
          return (hasMarker ? '1' : '0') + ':' + textLen + ':' + media;
        } catch (_) {
          return '1:0:0';
        }
      })();
    """.trimIndent()
  }

  private fun hasClearanceCookie(rawCookies: String): Boolean {
    if (rawCookies.isBlank()) return false
    val low = rawCookies.lowercase()
    return low.contains("cf_clearance=") ||
      low.contains("datadome=") ||
      low.contains("_px3=") ||
      low.contains("_px2=") ||
      low.contains("reese84=") ||
      low.contains("sucuri_cloudproxy_uuid") ||
      low.contains("waf_captcha")
  }

  private fun jsonToJsObject(src: JSONObject): JSObject {
    return runCatching { JSObject(src.toString()) }.getOrElse { JSObject() }
  }

  @SuppressLint("SetJavaScriptEnabled")
  @Command
  fun openChallengeSession(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(ChallengeSessionArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (args.url.isBlank() || parsedUri == null || !isPublicHttpUri(parsedUri)) {
      invoke.reject("disallowed or non-public URL")
      return
    }
    val host = parsedUri.host?.lowercase().orEmpty()
    val newFuture = CompletableFuture<JSONObject>()
    val existing = activeChallengeByHost.putIfAbsent(host, newFuture)
    if (existing != null) {
      ioExecutor.execute {
        try {
          val res = existing.get(310, TimeUnit.SECONDS)
          invoke.resolve(jsonToJsObject(res))
        } catch (ex: Throwable) {
          invoke.reject(ex.message ?: "challenge wait failed")
        }
      }
      return
    }

    mainHandler.post {
      if (activity.isFinishing || activity.isDestroyed) {
        val err = JSONObject().apply {
          put("verified", false)
          put("cancelled", false)
          put("timedOut", false)
          put("host", host)
          put("webviewError", "activity_unavailable")
        }
        activeChallengeByHost.remove(host, newFuture)
        newFuture.complete(err)
        invoke.resolve(jsonToJsObject(err))
        return@post
      }

      val finished = AtomicBoolean(false)
      val pageLoadedOnce = AtomicBoolean(false)
      var dialogRef: Dialog? = null
      var webViewRef: WebView? = null
      var pollTask: Runnable? = null
      var timeoutTask: Runnable? = null
      var usedUa = args.userAgent

      fun finishChallenge(verified: Boolean, cancelled: Boolean, timedOut: Boolean, webviewError: String? = null) {
        if (!finished.compareAndSet(false, true)) return
        pollTask?.let { mainHandler.removeCallbacks(it) }
        timeoutTask?.let { mainHandler.removeCallbacks(it) }
        activeInteractiveDismiss.set(null)
        val wv = webViewRef
        webViewRef = null
        val finalUrl = runCatching { wv?.url }.getOrNull()?.takeIf { !it.isNullOrBlank() } ?: args.url
        if (verified) {
          runCatching { CookieManager.getInstance().flush() }
        }
        if (wv != null) {
          runCatching { wv.stopLoading() }
          runCatching { wv.loadUrl("about:blank") }
          runCatching { (wv.parent as? ViewGroup)?.removeView(wv) }
          runCatching { wv.destroy() }
        }
        runCatching { dialogRef?.dismiss() }
        dialogRef = null
        val payload = JSONObject().apply {
          put("verified", verified)
          put("cancelled", cancelled)
          put("timedOut", timedOut)
          put("host", host)
          put("userAgent", usedUa)
          put("finalUrl", finalUrl)
          put("expiresInSecs", 7200)
          if (webviewError != null) put("webviewError", webviewError)
        }
        activeChallengeByHost.remove(host, newFuture)
        newFuture.complete(payload)
        invoke.resolve(jsonToJsObject(payload))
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
          text = host
          setTextColor(Color.WHITE)
          textSize = 14f
          maxLines = 1
          ellipsize = TextUtils.TruncateAt.END
          layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }

        val cancelBtn = Button(activity).apply {
          text = args.cancelLabel.ifBlank { "Cancel" }
          isAllCaps = false
          setTextColor(Color.parseColor("#D1D5DB"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener { finishChallenge(false, true, false) }
        }

        topBar.addView(titleView)
        topBar.addView(cancelBtn)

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
            setSupportMultipleWindows(false)
            javaScriptCanOpenWindowsAutomatically = false
            if (args.userAgent.isNotBlank()) {
              userAgentString = args.userAgent
            }
            usedUa = userAgentString.orEmpty()
          }
        }
        webViewRef = wv

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        cm.setAcceptThirdPartyCookies(wv, true)
        val initialCookies = runCatching { cm.getCookie(args.url) }.getOrNull().orEmpty()

        wv.webViewClient = object : WebViewClient() {
          override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
            val target = request?.url ?: return true
            return !isPublicHttpUri(target)
          }

          override fun onPageFinished(view: WebView?, url: String?) {
            super.onPageFinished(view, url)
            if (url != null && url != "about:blank") {
              pageLoadedOnce.set(true)
              val curHost = runCatching { Uri.parse(url).host }.getOrNull()
              if (!curHost.isNullOrBlank()) {
                titleView.text = curHost
              }
              view?.evaluateJavascript(buildChallengeHelperJs(), null)
            }
          }

          override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
            finishChallenge(false, false, false, "render_process_gone")
            return true
          }
        }

        root.addView(topBar)
        root.addView(wv)

        val dialog = Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen).apply {
          setContentView(root)
          setCancelable(true)
          setCanceledOnTouchOutside(false)
          setOnCancelListener { finishChallenge(false, true, false) }
        }
        dialogRef = dialog
        activeInteractiveDismiss.set { finishChallenge(false, true, false) }

        val timeoutRunnable = Runnable {
          finishChallenge(false, false, true)
        }
        timeoutTask = timeoutRunnable
        mainHandler.postDelayed(timeoutRunnable, 300_000L)

        val pollRunnable = object : Runnable {
          override fun run() {
            if (finished.get()) return
            val curWv = webViewRef ?: return
            val curUrl = curWv.url?.takeIf { it.isNotBlank() } ?: args.url
            val cookiesNow = runCatching {
              val a = cm.getCookie(curUrl).orEmpty()
              val b = cm.getCookie(args.url).orEmpty()
              "$a; $b"
            }.getOrDefault("")
            val freshClearance = hasClearanceCookie(cookiesNow) && !hasClearanceCookie(initialCookies)
            if (freshClearance) {
              finishChallenge(true, false, false)
              return
            }
            if (pageLoadedOnce.get()) {
              curWv.evaluateJavascript(buildChallengeProbeJs()) { raw ->
                if (finished.get()) return@evaluateJavascript
                val decoded = try {
                  if (raw == null || raw == "null") "" else org.json.JSONTokener(raw).nextValue().toString()
                } catch (_: Throwable) {
                  raw ?: ""
                }
                val parts = decoded.split(':')
                val hasMarker = parts.getOrNull(0) != "0"
                val textLen = parts.getOrNull(1)?.toIntOrNull() ?: 0
                val mediaCount = parts.getOrNull(2)?.toIntOrNull() ?: 0
                if (!hasMarker && (hasClearanceCookie(cookiesNow) || textLen >= 120 || mediaCount >= 1)) {
                  finishChallenge(true, false, false)
                  return@evaluateJavascript
                }
                if (!finished.get()) {
                  mainHandler.postDelayed(this, 500L)
                }
              }
            } else {
              mainHandler.postDelayed(this, 500L)
            }
          }
        }
        pollTask = pollRunnable
        mainHandler.postDelayed(pollRunnable, 500L)

        dialog.show()
        wv.loadUrl(args.url)
      } catch (t: Throwable) {
        finishChallenge(false, false, false, "WEBVIEW_UNAVAILABLE: ${t.message ?: t}")
      }
    }
  }

  @SuppressLint("SetJavaScriptEnabled")
  @Command
  fun openReaderWebView(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(ReaderWebViewArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (args.url.isBlank() || parsedUri == null || !isPublicHttpUri(parsedUri)) {
      invoke.reject("disallowed or non-public URL")
      return
    }

    mainHandler.post {
      if (activity.isFinishing || activity.isDestroyed) {
        invoke.reject("WEBVIEW_UNAVAILABLE: activity unavailable")
        return@post
      }
      activeInteractiveDismiss.getAndSet(null)?.invoke()

      val closed = AtomicBoolean(false)
      var dialogRef: Dialog? = null
      var webViewRef: WebView? = null
      var pendingNavEmit: Runnable? = null
      var lastUrl = args.url
      var lastTitle = args.displayTitle.trim().ifBlank { "Reader" }
      var isBookmarked = args.bookmarked

      fun emitNavEvent(url: String, title: String) {
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("mangaId", args.mangaId)
          put("url", url)
          put("title", title)
          put("timestampMs", System.currentTimeMillis())
        }
        main.dispatchWebEvent("rtmaga:webview-reader-nav", detail.toString())
      }

      var lastScrollEmitMs = 0L
      fun emitScrollRatioEvent(url: String, ratio: Double) {
        val now = System.currentTimeMillis()
        if (now - lastScrollEmitMs < 600L && ratio < 0.95) return
        lastScrollEmitMs = now
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("mangaId", args.mangaId)
          put("url", url)
          put("scrollRatio", ratio.coerceIn(0.0, 1.0))
        }
        main.dispatchWebEvent("rtmaga:webview-reader-scroll", detail.toString())
      }

      fun emitBookmarkEvent() {
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("mangaId", args.mangaId)
          put("url", lastUrl)
          put("title", lastTitle)
          put("bookmarked", isBookmarked)
        }
        main.dispatchWebEvent("rtmaga:webview-reader-bookmark", detail.toString())
      }

      fun finishReader(action: String, errorMsg: String? = null) {
        if (!closed.compareAndSet(false, true)) return
        pendingNavEmit?.let { mainHandler.removeCallbacks(it) }
        activeInteractiveDismiss.set(null)
        val wv = webViewRef
        webViewRef = null
        if (wv != null) {
          runCatching {
            val cur = wv.url
            if (!cur.isNullOrBlank() && cur != "about:blank") {
              lastUrl = cur
            }
            val t = wv.title
            if (!t.isNullOrBlank()) {
              lastTitle = t
            }
          }
          runCatching { CookieManager.getInstance().flush() }
          runCatching { wv.stopLoading() }
          runCatching { wv.loadUrl("about:blank") }
          runCatching { (wv.parent as? ViewGroup)?.removeView(wv) }
          runCatching { wv.destroy() }
        }
        runCatching { dialogRef?.dismiss() }
        dialogRef = null
        val res = JSObject().apply {
          put("action", action)
          put("finalUrl", lastUrl)
          put("finalTitle", lastTitle)
          put("bookmarked", isBookmarked)
          if (errorMsg != null) put("error", errorMsg)
        }
        invoke.resolve(res)
      }

      try {
        val density = activity.resources.displayMetrics.density.coerceAtLeast(1f)
        val padH = (10 * density).toInt()
        val padV = (6 * density).toInt()

        val root = LinearLayout(activity).apply {
          orientation = LinearLayout.VERTICAL
          setBackgroundColor(Color.parseColor("#0B0D12"))
          layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
          )
        }

        val topBar = LinearLayout(activity).apply {
          orientation = LinearLayout.HORIZONTAL
          gravity = Gravity.CENTER_VERTICAL
          setBackgroundColor(Color.parseColor("#161922"))
          setPadding(padH, padV, padH, padV)
          layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
          )
        }

        val closeBtn = Button(activity).apply {
          text = args.closeLabel.ifBlank { "Close" }
          isAllCaps = false
          textSize = 12f
          setTextColor(Color.parseColor("#E5E7EB"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener { finishReader("closed") }
        }

        val titleCol = LinearLayout(activity).apply {
          orientation = LinearLayout.VERTICAL
          layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }

        val titleView = TextView(activity).apply {
          text = lastTitle
          setTextColor(Color.WHITE)
          textSize = 13f
          maxLines = 1
          ellipsize = TextUtils.TruncateAt.END
        }

        val modeBadgeView = TextView(activity).apply {
          text = "WebView, no offline"
          setTextColor(Color.parseColor("#9CA3AF"))
          textSize = 10f
          maxLines = 1
        }
        titleCol.addView(titleView)
        titleCol.addView(modeBadgeView)

        val bookmarkBtn = Button(activity).apply {
          text = if (isBookmarked) args.bookmarkedLabel else args.bookmarkLabel
          isAllCaps = false
          textSize = 12f
          setTextColor(if (isBookmarked) Color.parseColor("#FACC15") else Color.parseColor("#D1D5DB"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener {
            isBookmarked = !isBookmarked
            text = if (isBookmarked) args.bookmarkedLabel else args.bookmarkLabel
            setTextColor(if (isBookmarked) Color.parseColor("#FACC15") else Color.parseColor("#D1D5DB"))
            emitBookmarkEvent()
          }
        }

        val normalBtn = Button(activity).apply {
          text = args.tryNormalLabel.ifBlank { "Normal" }
          isAllCaps = false
          textSize = 12f
          setTextColor(Color.parseColor("#93C5FD"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener { finishReader("normal_mode") }
        }

        topBar.addView(closeBtn)
        topBar.addView(titleCol)
        topBar.addView(bookmarkBtn)
        topBar.addView(normalBtn)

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
            builtInZoomControls = true
            displayZoomControls = false
            setSupportMultipleWindows(false)
            javaScriptCanOpenWindowsAutomatically = false
            if (args.userAgent.isNotBlank()) {
              userAgentString = args.userAgent
            }
          }
        }
        webViewRef = wv

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
          wv.setOnScrollChangeListener { view, _, scrollY, _, _ ->
            val targetWv = view as? WebView ?: return@setOnScrollChangeListener
            val contentH = (targetWv.contentHeight * targetWv.scale).coerceAtLeast(1f)
            val maxScroll = (contentH - targetWv.height).coerceAtLeast(1f)
            val ratio = (scrollY.toDouble() / maxScroll.toDouble()).coerceIn(0.0, 1.0)
            emitScrollRatioEvent(lastUrl, ratio)
          }
        }

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        cm.setAcceptThirdPartyCookies(wv, true)

        wv.webViewClient = object : WebViewClient() {
          override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
            val target = request?.url ?: return true
            return !isPublicHttpUri(target)
          }

          override fun onPageFinished(view: WebView?, url: String?) {
            super.onPageFinished(view, url)
            if (url.isNullOrBlank() || url == "about:blank") return
            lastUrl = url
            view?.evaluateJavascript("document.title || ''") { raw ->
              val decoded = try {
                if (raw == null || raw == "null") "" else org.json.JSONTokener(raw).nextValue().toString()
              } catch (_: Throwable) {
                ""
              }.trim()
              val effectiveTitle = decoded.ifBlank { view.title?.trim().orEmpty() }.ifBlank { lastTitle }
              lastTitle = effectiveTitle
              titleView.text = effectiveTitle
              pendingNavEmit?.let { mainHandler.removeCallbacks(it) }
              val navTask = Runnable { emitNavEvent(lastUrl, lastTitle) }
              pendingNavEmit = navTask
              mainHandler.postDelayed(navTask, 600L)
            }
          }

          override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
            finishReader("error", "WEBVIEW_UNAVAILABLE: render_process_gone")
            return true
          }
        }

        root.addView(topBar)
        root.addView(wv)

        val dialog = Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen).apply {
          setContentView(root)
          setCancelable(false)
          setCanceledOnTouchOutside(false)
          setOnKeyListener { _, keyCode, event ->
            if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
              val curWv = webViewRef
              if (curWv != null && curWv.canGoBack()) {
                curWv.goBack()
              } else {
                finishReader("closed")
              }
              true
            } else {
              false
            }
          }
        }
        dialogRef = dialog
        activeInteractiveDismiss.set { finishReader("closed") }
        dialog.show()
        wv.loadUrl(args.url)
      } catch (t: Throwable) {
        finishReader("error", "WEBVIEW_UNAVAILABLE: ${t.message ?: t}")
      }
    }
  }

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
      if (!simpleWebPermit.tryAcquire(25, TimeUnit.SECONDS)) {
        val staleKeys = simpleSessions.keys.toList()
        for (staleId in staleKeys) {
          val stale = simpleSessions.remove(staleId)
          if (stale != null) {
            val l = CountDownLatch(1)
            mainHandler.post {
              try {
                stale.webView?.let { wv ->
                  wv.stopLoading()
                  wv.removeJavascriptInterface("RtMagaSimple")
                  wv.loadUrl("about:blank")
                  (wv.parent as? ViewGroup)?.removeView(wv)
                  wv.destroy()
                }
                stale.webView = null
              } finally {
                l.countDown()
              }
            }
            l.await(3, TimeUnit.SECONDS)
            simpleWebPermit.release()
          }
        }
        if (!simpleWebPermit.tryAcquire(5, TimeUnit.SECONDS)) {
          invoke.reject("webview busy timeout")
          return@execute
        }
      }
      var keepPermit = false
      try {
        val loaded = CountDownLatch(1)
        val session = SimpleSession(args.sessionId)
        simpleSessions[args.sessionId] = session
        val initError = AtomicReference<String?>(null)
        val captureHookJs = buildSimpleJsonCaptureHookJs()
        mainHandler.post {
          try {
            val wv = WebView(activity)
            val parsedTarget = runCatching { Uri.parse(args.url) }.getOrNull()
            val pageOrigin = if (parsedTarget != null && parsedTarget.scheme != null && parsedTarget.host != null) {
              "${parsedTarget.scheme}://${parsedTarget.host}".lowercase()
            } else {
              ""
            }
            CookieManager.getInstance().setAcceptCookie(true)
            CookieManager.getInstance().setAcceptThirdPartyCookies(wv, true)
            wv.settings.javaScriptEnabled = true
            wv.settings.domStorageEnabled = true
            wv.settings.loadsImagesAutomatically = true
            wv.settings.blockNetworkImage = false
            wv.settings.mediaPlaybackRequiresUserGesture = true
            wv.settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            wv.settings.userAgentString = args.userAgent
            wv.visibility = View.INVISIBLE
            wv.alpha = 0f
            wv.isClickable = false
            wv.isFocusable = false
            wv.isFocusableInTouchMode = false
            wv.setOnTouchListener { _, _ -> false }
            if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
              runCatching {
                WebViewCompat.addDocumentStartJavaScript(wv, captureHookJs, setOf("*"))
              }
            }
            wv.addJavascriptInterface(object {
              @JavascriptInterface
              fun onSimpleEvalDone(callId: String, value: String?) {
                session.evalCallbacks.remove(callId)?.complete(value ?: "")
              }
            }, "RtMagaSimple")
            val settled = AtomicBoolean(false)
            wv.webViewClient = object : WebViewClient() {
              override fun shouldInterceptRequest(
                view: WebView?,
                request: WebResourceRequest?,
              ): WebResourceResponse? {
                val reqUri = request?.url ?: return null
                if (pageOrigin.isNotEmpty() && shouldBlockResource(reqUri, pageOrigin)) {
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

              override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?,
              ): Boolean {
                val target = request?.url ?: return true
                if (target.scheme.equals("javascript", ignoreCase = true)) {
                  return false
                }
                return !isPublicHttpUri(target)
              }

              override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                super.onPageStarted(view, url, favicon)
                view?.evaluateJavascript(captureHookJs, null)
              }

              override fun onReceivedError(
                view: WebView?,
                request: WebResourceRequest?,
                error: WebResourceError?,
              ) {
                super.onReceivedError(view, request, error)
                if (request?.isForMainFrame == true && error != null) {
                  val desc = error.description?.toString().orEmpty()
                  val code = error.errorCode
                  if (desc.contains("ERR_CONNECTION_RESET", ignoreCase = true) ||
                    desc.contains("ERR_INTERNET_DISCONNECTED", ignoreCase = true) ||
                    desc.contains("ERR_TIMED_OUT", ignoreCase = true) ||
                    code == ERROR_CONNECT ||
                    code == ERROR_TIMEOUT ||
                    code == ERROR_HOST_LOOKUP ||
                    code == ERROR_IO
                  ) {
                    session.mainFrameError = "net_error $code $desc"
                    if (settled.compareAndSet(false, true)) {
                      loaded.countDown()
                    }
                  }
                }
              }

              override fun onPageFinished(view: WebView?, url: String?) {
                if (settled.compareAndSet(false, true)) {
                  mainHandler.postDelayed({ loaded.countDown() }, 1200L)
                }
              }

              override fun onRenderProcessGone(
                view: WebView?,
                detail: RenderProcessGoneDetail?,
              ): Boolean {
                session.mainFrameError = "WEBVIEW_UNAVAILABLE: render_process_gone"
                session.webView = null
                session.evalCallbacks.values.forEach { it.complete("") }
                session.evalCallbacks.clear()
                loaded.countDown()
                return true
              }
            }
            val root = activity.findViewById<ViewGroup>(android.R.id.content)
            root.addView(wv, 0, ViewGroup.LayoutParams(VIEWPORT_WIDTH_PX, VIEWPORT_HEIGHT_PX))
            session.webView = wv
            wv.loadUrl(args.url)
          } catch (t: Throwable) {
            initError.set("WEBVIEW_UNAVAILABLE: ${t.message ?: t}")
            loaded.countDown()
          }
        }
        loaded.await(15, TimeUnit.SECONDS)
        val errMsg = initError.get() ?: session.mainFrameError
        if (errMsg != null) {
          val cleanupLatch = CountDownLatch(1)
          mainHandler.post {
            try {
              session.webView?.let { wv ->
                wv.stopLoading()
                wv.removeJavascriptInterface("RtMagaSimple")
                wv.loadUrl("about:blank")
                (wv.parent as? ViewGroup)?.removeView(wv)
                wv.destroy()
              }
              session.webView = null
            } finally {
              cleanupLatch.countDown()
            }
          }
          cleanupLatch.await(3, TimeUnit.SECONDS)
          simpleSessions.remove(args.sessionId)
          invoke.reject(errMsg)
        } else if (session.webView != null) {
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
          val value = future.get(25, TimeUnit.SECONDS)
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

  private class BoundedClosingInputStream(
    private val delegate: InputStream,
    private val conn: HttpURLConnection,
    private val maxBytes: Long,
  ) : InputStream() {
    private var readTotal = 0L

    override fun read(): Int {
      val b = delegate.read()
      if (b >= 0) {
        readTotal += 1L
        if (readTotal > maxBytes) {
          close()
          throw IOException("intercepted image exceeded max size limit")
        }
      }
      return b
    }

    override fun read(b: ByteArray, off: Int, len: Int): Int {
      val n = delegate.read(b, off, len)
      if (n > 0) {
        readTotal += n.toLong()
        if (readTotal > maxBytes) {
          close()
          throw IOException("intercepted image exceeded max size limit")
        }
      }
      return n
    }

    override fun close() {
      try {
        delegate.close()
      } finally {
        runCatching { conn.disconnect() }
      }
    }
  }

  private fun buildC1bMinimalHookJs(): String {
    return """
      (function(){
        if (window.__rtmagaC1bHooksInstalled) return;
        window.__rtmagaC1bHooksInstalled = true;
        try {
          const imgProto = typeof HTMLImageElement !== 'undefined' && HTMLImageElement.prototype;
          if (imgProto) {
            const srcDesc = Object.getOwnPropertyDescriptor(imgProto, 'src');
            if (srcDesc && typeof srcDesc.set === 'function') {
              Object.defineProperty(imgProto, 'src', {
                configurable: true,
                enumerable: srcDesc.enumerable,
                get: srcDesc.get,
                set: function(val) {
                  try {
                    if (!this.crossOrigin && !this.hasAttribute('crossorigin')) {
                      this.crossOrigin = 'anonymous';
                    }
                  } catch (_) {}
                  return srcDesc.set.call(this, val);
                }
              });
            }
            const origSetAttr = imgProto.setAttribute;
            if (typeof origSetAttr === 'function') {
              imgProto.setAttribute = function(name, value) {
                try {
                  if (typeof name === 'string' && name.toLowerCase() === 'src' && !this.crossOrigin && !this.hasAttribute('crossorigin')) {
                    this.crossOrigin = 'anonymous';
                  }
                } catch (_) {}
                return origSetAttr.apply(this, arguments);
              };
            }
          }
          const OrigImage = window.Image;
          if (typeof OrigImage === 'function') {
            const WrappedImage = function(w, h) {
              const inst = arguments.length === 0 ? new OrigImage() : (arguments.length === 1 ? new OrigImage(w) : new OrigImage(w, h));
              try {
                if (!inst.crossOrigin && !inst.hasAttribute('crossorigin')) {
                  inst.crossOrigin = 'anonymous';
                }
              } catch (_) {}
              return inst;
            };
            WrappedImage.prototype = OrigImage.prototype;
            try { Object.setPrototypeOf(WrappedImage, OrigImage); } catch (_) {}
            window.Image = WrappedImage;
          }
          const origCreateEl = Document.prototype.createElement;
          if (typeof origCreateEl === 'function') {
            Document.prototype.createElement = function(tagName) {
              const el = origCreateEl.apply(this, arguments);
              try {
                if (typeof tagName === 'string' && tagName.toLowerCase() === 'img' && el && !el.crossOrigin && !el.hasAttribute('crossorigin')) {
                  el.crossOrigin = 'anonymous';
                }
              } catch (_) {}
              return el;
            };
          }
        } catch (_) {}
        try {
          const canvasProto = typeof HTMLCanvasElement !== 'undefined' && HTMLCanvasElement.prototype;
          if (canvasProto && typeof canvasProto.getContext === 'function') {
            const origGetContext = canvasProto.getContext;
            canvasProto.getContext = function(contextType, contextAttributes) {
              try {
                const kind = typeof contextType === 'string' ? contextType.toLowerCase() : '';
                if (kind === 'webgl' || kind === 'webgl2' || kind === 'experimental-webgl') {
                  const merged = Object.assign({}, contextAttributes || {}, { preserveDrawingBuffer: true });
                  return origGetContext.call(this, contextType, merged);
                }
              } catch (_) {}
              return origGetContext.apply(this, arguments);
            };
          }
        } catch (_) {}
      })();
    """.trimIndent()
  }

  private fun isC1bInterceptableImageRequest(request: WebResourceRequest): Boolean {
    if (!request.method.equals("GET", ignoreCase = true)) return false
    val uri = request.url ?: return false
    if (!isPublicHttpUri(uri)) return false
    val headers = request.requestHeaders ?: emptyMap()
    val dest = headers.entries.firstOrNull { it.key.equals("Sec-Fetch-Dest", ignoreCase = true) }?.value?.lowercase()
    if (dest == "image") return true
    val accept = headers.entries.firstOrNull { it.key.equals("Accept", ignoreCase = true) }?.value?.lowercase().orEmpty()
    if (accept.contains("image/") && !accept.contains("text/html")) return true
    val path = uri.path?.lowercase().orEmpty()
    return path.endsWith(".jpg") || path.endsWith(".jpeg") || path.endsWith(".png") ||
      path.endsWith(".webp") || path.endsWith(".gif") || path.endsWith(".avif") || path.endsWith(".bmp")
  }

  private fun streamImageForC1bCors(
    initialUri: Uri,
    pageUrl: String,
    pageOrigin: String,
    userAgent: String,
  ): WebResourceResponse? {
    var currentUri = initialUri
    val cm = CookieManager.getInstance()
    for (hop in 0 until 5) {
      if (!isPublicHttpUri(currentUri)) return null
      var conn: HttpURLConnection? = null
      try {
        conn = (URL(currentUri.toString()).openConnection() as HttpURLConnection).apply {
          requestMethod = "GET"
          instanceFollowRedirects = false
          connectTimeout = INTERCEPT_FETCH_TIMEOUT_MS
          readTimeout = INTERCEPT_FETCH_TIMEOUT_MS
          doInput = true
          if (userAgent.isNotBlank()) setRequestProperty("User-Agent", userAgent)
          if (pageUrl.isNotBlank()) setRequestProperty("Referer", pageUrl)
          val cookie = runCatching { cm.getCookie(currentUri.toString()) }.getOrNull()
          if (!cookie.isNullOrBlank()) setRequestProperty("Cookie", cookie)
          setRequestProperty("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
        }
        val status = conn.responseCode
        if (status in 300..399) {
          val loc = conn.getHeaderField("Location")?.trim()
          conn.disconnect()
          if (loc.isNullOrBlank()) return null
          val nextUrl = runCatching { URL(URL(currentUri.toString()), loc).toString() }.getOrNull() ?: return null
          currentUri = runCatching { Uri.parse(nextUrl) }.getOrNull() ?: return null
          continue
        }
        if (status !in 200..299) {
          conn.disconnect()
          return null
        }
        val rawCt = conn.contentType?.trim().orEmpty()
        val mime = rawCt.substringBefore(';').trim().lowercase()
        if (!mime.startsWith("image/")) {
          conn.disconnect()
          return null
        }
        val contentLen = conn.contentLengthLong
        if (contentLen > INTERCEPT_MAX_IMAGE_BYTES) {
          conn.disconnect()
          return null
        }
        val bounded = BoundedClosingInputStream(conn.inputStream, conn, INTERCEPT_MAX_IMAGE_BYTES)
        val headers = linkedMapOf(
          "Access-Control-Allow-Origin" to pageOrigin,
          "Access-Control-Allow-Credentials" to "true",
          "Vary" to "Origin",
          "Content-Type" to rawCt.ifBlank { mime },
        )
        return WebResourceResponse(mime, null, 200, "OK", headers, bounded)
      } catch (_: Throwable) {
        runCatching { conn?.disconnect() }
        return null
      }
    }
    return null
  }

  private fun evalJsSync(wv: WebView, script: String, timeoutSec: Long = 20L): String? {
    val fut = CompletableFuture<String?>()
    mainHandler.post {
      try {
        wv.evaluateJavascript(script) { raw ->
          val decoded = try {
            if (raw == null || raw == "null") null else org.json.JSONTokener(raw).nextValue().toString()
          } catch (_: Throwable) {
            raw
          }
          fut.complete(decoded)
        }
      } catch (_: Throwable) {
        fut.complete(null)
      }
    }
    return runCatching { fut.get(timeoutSec, TimeUnit.SECONDS) }.getOrNull()
  }

  private fun pullChunkedHandleToFile(
    wv: WebView,
    handleName: String,
    totalBytes: Int,
    outFile: File,
  ): Boolean {
    if (totalBytes <= 0 || handleName.isBlank()) return false
    val qHandle = JSONObject.quote(handleName)
    var offset = 0
    return try {
      FileOutputStream(outFile).use { fos ->
        while (offset < totalBytes) {
          val js = "(function(){try{var fn=window[$qHandle];return typeof fn==='function'?fn($offset,$TRANSFER_CHUNK_BYTES):'';}catch(_){return '';}})()"
          val b64 = evalJsSync(wv, js, 15L) ?: return false
          if (b64.isEmpty()) return false
          val chunk = Base64.decode(b64, Base64.DEFAULT)
          if (chunk.isEmpty()) return false
          fos.write(chunk)
          offset += chunk.size
        }
        fos.flush()
      }
      evalJsSync(wv, "(function(){try{var fn=window[$qHandle];if(typeof fn==='function')fn(-1,0);delete window[$qHandle];}catch(_){}})()", 5L)
      outFile.length() > 0L
    } catch (_: Throwable) {
      runCatching { outFile.delete() }
      evalJsSync(wv, "(function(){try{delete window[$qHandle];}catch(_){}})()", 5L)
      false
    }
  }

  @Volatile
  private var pooledOffscreenWebView: WebView? = null
  @Volatile
  private var idleTeardownTask: Runnable? = null
  private val cancelledStagingDirs: ConcurrentHashMap.KeySetView<String, Boolean> =
    ConcurrentHashMap.newKeySet()
  private val activeLayer4Cancel = AtomicBoolean(false)

  @Command
  fun cancelCanvasJob(invoke: Invoke) {
    val args = runCatching { invoke.parseArgs(CancelCanvasJobArgs::class.java) }.getOrNull()
    val dir = args?.stagingDir?.trim().orEmpty()
    if (dir.isNotEmpty()) {
      cancelledStagingDirs.add(dir)
    }
    activeLayer4Cancel.set(true)
    invoke.resolve(JSObject().apply { put("ok", true) })
  }

  private fun writeCanvasProgress(staging: File, saved: Int, total: Int?, hint: String?) {
    runCatching {
      val obj = JSONObject().apply {
        put("saved", saved)
        if (total != null && total > 0) put("total", total)
        if (!hint.isNullOrBlank()) put("hint", hint)
      }
      val tmp = File(staging, ".canvas_progress.tmp")
      val dst = File(staging, ".canvas_progress.json")
      tmp.writeText(obj.toString())
      if (!tmp.renameTo(dst)) {
        dst.writeText(obj.toString())
        tmp.delete()
      }
    }
  }

  private fun buildHardenedOffscreenChromeClient(): WebChromeClient {
    return object : WebChromeClient() {
      override fun onCreateWindow(
        view: WebView?,
        isDialog: Boolean,
        isUserGesture: Boolean,
        resultMsg: Message?,
      ): Boolean = false

      override fun onJsAlert(
        view: WebView?,
        url: String?,
        message: String?,
        result: JsResult?,
      ): Boolean {
        result?.cancel()
        return true
      }

      override fun onJsConfirm(
        view: WebView?,
        url: String?,
        message: String?,
        result: JsResult?,
      ): Boolean {
        result?.cancel()
        return true
      }

      override fun onJsPrompt(
        view: WebView?,
        url: String?,
        message: String?,
        defaultValue: String?,
        result: JsPromptResult?,
      ): Boolean {
        result?.cancel()
        return true
      }

      override fun onJsBeforeUnload(
        view: WebView?,
        url: String?,
        message: String?,
        result: JsResult?,
      ): Boolean {
        result?.cancel()
        return true
      }

      override fun onShowFileChooser(
        webView: WebView?,
        filePathCallback: ValueCallback<Array<Uri>>?,
        fileChooserParams: FileChooserParams?,
      ): Boolean {
        filePathCallback?.onReceiveValue(null)
        return false
      }

      override fun onGeolocationPermissionsShowPrompt(
        origin: String?,
        callback: GeolocationPermissions.Callback?,
      ) {
        callback?.invoke(origin, false, false)
      }

      override fun onPermissionRequest(request: PermissionRequest?) {
        request?.deny()
      }
    }
  }

  @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
  private fun configureHardenedOffscreenWebView(wv: WebView, userAgent: String) {
    CookieManager.getInstance().setAcceptCookie(true)
    CookieManager.getInstance().setAcceptThirdPartyCookies(wv, true)
    wv.settings.apply {
      javaScriptEnabled = true
      domStorageEnabled = true
      loadsImagesAutomatically = true
      blockNetworkImage = false
      mediaPlaybackRequiresUserGesture = true
      setSupportMultipleWindows(false)
      javaScriptCanOpenWindowsAutomatically = false
      allowFileAccess = false
      allowContentAccess = false
      mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
      if (userAgent.isNotBlank()) userAgentString = userAgent
    }
    wv.visibility = View.VISIBLE
    wv.alpha = 0f
    wv.isClickable = false
    wv.isFocusable = false
    wv.isFocusableInTouchMode = false
    wv.descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
    wv.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    wv.setOnTouchListener { _, _ -> false }
    wv.webChromeClient = buildHardenedOffscreenChromeClient()
    wv.setDownloadListener { _, _, _, _, _ -> }
  }

  private fun acquireManagedOffscreenWebView(userAgent: String, freshInstance: Boolean = false): WebView {
    idleTeardownTask?.let { mainHandler.removeCallbacks(it) }
    idleTeardownTask = null
    if (freshInstance) {
      pooledOffscreenWebView?.let { old ->
        runCatching { old.stopLoading() }
        runCatching { old.loadUrl("about:blank") }
        runCatching { (old.parent as? ViewGroup)?.removeView(old) }
        runCatching { old.destroy() }
      }
      pooledOffscreenWebView = null
    }
    val existing = pooledOffscreenWebView
    val wv = if (existing != null) {
      runCatching { existing.stopLoading() }
      existing
    } else {
      val created = WebView(activity)
      val root = activity.findViewById<ViewGroup>(android.R.id.content)
      root.addView(created, 0, ViewGroup.LayoutParams(VIEWPORT_WIDTH_PX, VIEWPORT_HEIGHT_PX))
      pooledOffscreenWebView = created
      created
    }
    configureHardenedOffscreenWebView(wv, userAgent)
    return wv
  }

  private fun releaseManagedOffscreenWebView(forceDestroy: Boolean = false) {
    val task = Runnable {
      val wv = pooledOffscreenWebView
      pooledOffscreenWebView = null
      idleTeardownTask = null
      if (wv != null) {
        runCatching { wv.stopLoading() }
        runCatching { wv.loadUrl("about:blank") }
        runCatching { (wv.parent as? ViewGroup)?.removeView(wv) }
        runCatching { wv.destroy() }
      }
    }
    idleTeardownTask?.let { mainHandler.removeCallbacks(it) }
    if (forceDestroy) {
      mainHandler.post(task)
    } else {
      mainHandler.post {
        pooledOffscreenWebView?.let { wv ->
          runCatching { wv.stopLoading() }
          runCatching { wv.loadUrl("about:blank") }
        }
      }
      idleTeardownTask = task
      mainHandler.postDelayed(task, OFFSCREEN_WEBVIEW_IDLE_MS)
    }
  }

  private fun shouldBlockOffscreenNavigation(target: Uri?, pageOrigin: String): Boolean {
    if (target == null) return true
    if (!isPublicHttpUri(target)) return true
    return shouldBlockResource(target, pageOrigin)
  }

  private fun muteOffscreenMedia(wv: WebView?) {
    wv?.evaluateJavascript(
      "(function(){try{for(const m of document.querySelectorAll('audio,video')){m.muted=true;m.pause();}}catch(_){}})()",
      null,
    )
  }

  @Command
  fun supportsDocumentStartScript(invoke: Invoke) {
    val supported = WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)
    invoke.resolve(JSObject().apply { put("supported", supported) })
  }

  private fun isProcessInForeground(): Boolean {
    return runCatching {
      ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)
    }.getOrDefault(true)
  }

  @Command
  fun isAppInForeground(invoke: Invoke) {
    invoke.resolve(JSObject().apply { put("foreground", isProcessInForeground()) })
  }

  private fun bitmapFingerprintAndBlank(bmp: Bitmap): Pair<Long, Boolean> {
    val w = bmp.width
    val h = bmp.height
    if (w <= 0 || h <= 0) return 0L to true
    val stepX = (w / 24).coerceAtLeast(1)
    val stepY = (h / 24).coerceAtLeast(1)
    val firstPx = bmp.getPixel(0, 0)
    var uniform = true
    var allTransparent = true
    var hash = -3750763034362895579L
    var y = 0
    while (y < h) {
      var x = 0
      while (x < w) {
        val px = bmp.getPixel(x, y)
        if ((px ushr 24) > 2) allTransparent = false
        if (px != firstPx) uniform = false
        hash = (hash xor px.toLong()) * 1099511628211L
        x += stepX
      }
      y += stepY
    }
    return hash to (allTransparent || uniform)
  }

  private fun drawWebViewSnapshot(wv: WebView): Bitmap? {
    fun drawOnce(forceSoftware: Boolean): Bitmap? {
      val latch = CountDownLatch(1)
      var out: Bitmap? = null
      mainHandler.post {
        try {
          if (forceSoftware && wv.layerType != View.LAYER_TYPE_SOFTWARE) {
            wv.setLayerType(View.LAYER_TYPE_SOFTWARE, null)
            wv.invalidate()
          }
          val w = wv.width.coerceIn(1, VIEWPORT_WIDTH_PX)
          val h = wv.height.coerceIn(1, VIEWPORT_HEIGHT_PX)
          val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
          val canvas = Canvas(bmp)
          wv.draw(canvas)
          out = bmp
        } catch (_: Throwable) {
          out?.recycle()
          out = null
        } finally {
          latch.countDown()
        }
      }
      runCatching { latch.await(3_000L, TimeUnit.MILLISECONDS) }
      return out
    }
    val hw = drawOnce(false)
    if (hw != null && !bitmapFingerprintAndBlank(hw).second) {
      return hw
    }
    hw?.recycle()
    runCatching { Thread.sleep(80L) }
    return drawOnce(true)
  }

  private fun writeBitmapWithSizeThreshold(bmp: Bitmap, stagingDir: File, baseName: String): File? {
    val pngFile = File(stagingDir, "$baseName.png")
    return try {
      FileOutputStream(pngFile).use { fos ->
        bmp.compress(Bitmap.CompressFormat.PNG, 100, fos)
      }
      if (pngFile.length() > PNG_TO_WEBP_THRESHOLD_BYTES.toLong()) {
        val webpFile = File(stagingDir, "$baseName.webp")
        val fmt = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
          Bitmap.CompressFormat.WEBP_LOSSY
        } else {
          @Suppress("DEPRECATION")
          Bitmap.CompressFormat.WEBP
        }
        FileOutputStream(webpFile).use { fos ->
          bmp.compress(fmt, 95, fos)
        }
        if (webpFile.length() > 0L) {
          pngFile.delete()
          webpFile
        } else {
          webpFile.delete()
          pngFile
        }
      } else {
        pngFile
      }
    } catch (_: Throwable) {
      runCatching { pngFile.delete() }
      null
    }
  }

  @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
  @Command
  fun runLayer4Collect(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(Layer4CollectArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (args.url.isBlank() || parsedUri == null || !isPublicHttpUri(parsedUri) || args.script.isBlank()) {
      invoke.reject("invalid url or script")
      return
    }
    val pageOrigin = buildOrigin(parsedUri)
    ioExecutor.execute {
      if (!simpleWebPermit.tryAcquire(25, TimeUnit.SECONDS)) {
        invoke.reject("webview busy")
        return@execute
      }
      var wvRef: WebView? = null
      try {
        activeLayer4Cancel.set(false)
        val loaded = CountDownLatch(1)
        val initErr = AtomicReference<String?>(null)
        mainHandler.post {
          try {
            val wv = acquireManagedOffscreenWebView(args.userAgent, freshInstance = false)
            wvRef = wv
            val settled = AtomicBoolean(false)
            wv.webViewClient = object : WebViewClient() {
              override fun shouldInterceptRequest(view: WebView?, request: WebResourceRequest?): WebResourceResponse? {
                val reqUri = request?.url ?: return null
                if (shouldBlockResource(reqUri, pageOrigin)) {
                  return WebResourceResponse("text/plain", "utf-8", 204, "No Content", emptyMap(), ByteArrayInputStream(ByteArray(0)))
                }
                return null
              }

              override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                return shouldBlockOffscreenNavigation(request?.url, pageOrigin)
              }

              override fun onPageFinished(view: WebView?, url: String?) {
                val cur = url?.trim().orEmpty()
                if (cur.isEmpty() || cur.equals("about:blank", ignoreCase = true)) return
                muteOffscreenMedia(view)
                if (settled.compareAndSet(false, true)) {
                  mainHandler.postDelayed({ loaded.countDown() }, 1200L)
                }
              }

              override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
                initErr.set("render_process_gone")
                pooledOffscreenWebView = null
                loaded.countDown()
                return true
              }
            }
            wv.loadUrl(args.url)
          } catch (t: Throwable) {
            initErr.set(t.message ?: "webview_init_failed")
            loaded.countDown()
          }
        }
        loaded.await(20, TimeUnit.SECONDS)
        if (initErr.get() == "render_process_gone") {
          var restartOk = false
          for (attempt in 0 until RENDERER_RESTART_MAX) {
            initErr.set(null)
            val retryLoaded = CountDownLatch(1)
            mainHandler.post {
              try {
                val fresh = acquireManagedOffscreenWebView(args.userAgent, freshInstance = true)
                wvRef = fresh
                val settledRetry = AtomicBoolean(false)
                fresh.webViewClient = object : WebViewClient() {
                  override fun shouldInterceptRequest(view: WebView?, request: WebResourceRequest?): WebResourceResponse? {
                    val reqUri = request?.url ?: return null
                    if (shouldBlockResource(reqUri, pageOrigin)) {
                      return WebResourceResponse("text/plain", "utf-8", 204, "No Content", emptyMap(), ByteArrayInputStream(ByteArray(0)))
                    }
                    return null
                  }

                  override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                    return shouldBlockOffscreenNavigation(request?.url, pageOrigin)
                  }

                  override fun onPageFinished(view: WebView?, url: String?) {
                    val cur = url?.trim().orEmpty()
                    if (cur.isEmpty() || cur.equals("about:blank", ignoreCase = true)) return
                    muteOffscreenMedia(view)
                    if (settledRetry.compareAndSet(false, true)) {
                      mainHandler.postDelayed({ retryLoaded.countDown() }, 1200L)
                    }
                  }

                  override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
                    initErr.set("render_process_gone")
                    pooledOffscreenWebView = null
                    retryLoaded.countDown()
                    return true
                  }
                }
                fresh.loadUrl(args.url)
              } catch (t: Throwable) {
                initErr.set(t.message ?: "webview_restart_failed")
                retryLoaded.countDown()
              }
            }
            retryLoaded.await(20, TimeUnit.SECONDS)
            if (initErr.get() == null && wvRef != null) {
              restartOk = true
              break
            }
          }
          if (!restartOk) {
            invoke.reject("renderer_crashed")
            return@execute
          }
        }
        val wv = wvRef
        val loadErr = initErr.get()
        if (loadErr != null || wv == null) {
          invoke.reject(loadErr ?: "webview_unavailable")
          return@execute
        }

        val randBytes = ByteArray(12)
        secureRandom.nextBytes(randBytes)
        val resKey = "__rt_l4_" + randBytes.joinToString("") { "%02x".format(it) }
        val qResKey = JSONObject.quote(resKey)
        val noGrowth = args.noGrowthChecks.coerceIn(1, 10)
        val launchJs = """
          (function(){
            window[$qResKey] = null;
            Promise.resolve().then(function(){ return (${args.script})($noGrowth); }).then(function(v){
              window[$qResKey] = (typeof v === 'string') ? v : JSON.stringify(v || {});
            }).catch(function(e){
              window[$qResKey] = JSON.stringify({ error: String(e || 'layer4_js_error'), items: [], canvases: [] });
            });
            return '1';
          })()
        """.trimIndent()
        evalJsSync(wv, launchJs, 10L)

        var resRaw = "{}"
        val deadline = System.currentTimeMillis() + 45_000L
        while (System.currentTimeMillis() < deadline) {
          if (activeLayer4Cancel.get()) {
            invoke.reject("cancelled")
            return@execute
          }
          val polled = evalJsSync(
            wv,
            "(function(){var v=window[$qResKey];if(v!=null){delete window[$qResKey];return v;}return '';})()",
            5L,
          )
          if (!polled.isNullOrEmpty()) {
            resRaw = polled
            break
          }
          runCatching { Thread.sleep(150L) }
        }
        invoke.resolve(JSObject().apply { put("json", resRaw) })
      } catch (t: Throwable) {
        invoke.reject(t.message ?: "layer4_collect_failed")
      } finally {
        releaseManagedOffscreenWebView(forceDestroy = false)
        wvRef = null
        simpleWebPermit.release()
      }
    }
  }

  @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
  @Command
  fun runCanvasC2Pass(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(CanvasC2PassArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (args.url.isBlank() || parsedUri == null || !isPublicHttpUri(parsedUri) || args.stagingDir.isBlank()) {
      invoke.reject("invalid url or stagingDir")
      return
    }

    ioExecutor.execute {
      if (!simpleWebPermit.tryAcquire(25, TimeUnit.SECONDS)) {
        invoke.reject("webview busy")
        return@execute
      }
      var wvRef: WebView? = null
      try {
        val staging = File(args.stagingDir)
        staging.mkdirs()
        val pageOrigin = buildOrigin(parsedUri)
        val loaded = CountDownLatch(1)
        val initErr = AtomicReference<String?>(null)
        mainHandler.post {
          try {
            val wv = acquireManagedOffscreenWebView(args.userAgent, freshInstance = true)
            wv.setLayerType(View.LAYER_TYPE_SOFTWARE, null)
            wvRef = wv
            val settled = AtomicBoolean(false)
            wv.webViewClient = object : WebViewClient() {
              override fun shouldInterceptRequest(view: WebView?, request: WebResourceRequest?): WebResourceResponse? {
                val reqUri = request?.url ?: return null
                if (shouldBlockResource(reqUri, pageOrigin)) {
                  return WebResourceResponse("text/plain", "utf-8", 204, "No Content", emptyMap(), ByteArrayInputStream(ByteArray(0)))
                }
                return null
              }

              override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                return shouldBlockOffscreenNavigation(request?.url, pageOrigin)
              }

              override fun onPageFinished(view: WebView?, url: String?) {
                val cur = url?.trim().orEmpty()
                if (cur.isEmpty() || cur.equals("about:blank", ignoreCase = true)) return
                muteOffscreenMedia(view)
                if (settled.compareAndSet(false, true)) {
                  mainHandler.postDelayed({ loaded.countDown() }, 1200L)
                }
              }

              override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
                initErr.set("render_process_gone")
                pooledOffscreenWebView = null
                loaded.countDown()
                return true
              }
            }
            wv.loadUrl(args.url)
          } catch (t: Throwable) {
            initErr.set(t.message ?: "webview_init_failed")
            loaded.countDown()
          }
        }
        loaded.await(20, TimeUnit.SECONDS)
        if (initErr.get() == "render_process_gone") {
          var restartOk = false
          for (attempt in 0 until RENDERER_RESTART_MAX) {
            initErr.set(null)
            val retryLoaded = CountDownLatch(1)
            mainHandler.post {
              try {
                val fresh = acquireManagedOffscreenWebView(args.userAgent, freshInstance = true)
                fresh.setLayerType(View.LAYER_TYPE_SOFTWARE, null)
                wvRef = fresh
                val settledRetry = AtomicBoolean(false)
                fresh.webViewClient = object : WebViewClient() {
                  override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                    return shouldBlockOffscreenNavigation(request?.url, pageOrigin)
                  }

                  override fun onPageFinished(view: WebView?, url: String?) {
                    val cur = url?.trim().orEmpty()
                    if (cur.isEmpty() || cur.equals("about:blank", ignoreCase = true)) return
                    muteOffscreenMedia(view)
                    if (settledRetry.compareAndSet(false, true)) {
                      mainHandler.postDelayed({ retryLoaded.countDown() }, 1200L)
                    }
                  }

                  override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
                    initErr.set("render_process_gone")
                    pooledOffscreenWebView = null
                    retryLoaded.countDown()
                    return true
                  }
                }
                fresh.loadUrl(args.url)
              } catch (t: Throwable) {
                initErr.set(t.message ?: "webview_restart_failed")
                retryLoaded.countDown()
              }
            }
            retryLoaded.await(20, TimeUnit.SECONDS)
            if (initErr.get() == null && wvRef != null) {
              restartOk = true
              break
            }
          }
          if (!restartOk) {
            invoke.reject("renderer_crashed")
            return@execute
          }
        }
        val wv = wvRef
        val loadErr = initErr.get()
        if (loadErr != null || wv == null) {
          invoke.reject(loadErr ?: "webview_unavailable")
          return@execute
        }

        val targetSet = HashSet<Int>()
        val hasTargets = !args.targetIndicesJson.isNullOrBlank()
        if (hasTargets) {
          runCatching {
            val arr = org.json.JSONArray(args.targetIndicesJson)
            for (i in 0 until arr.length()) targetSet.add(arr.getInt(i))
          }
        }

        val preScrollKey2 = "__rt_sc2_" + secureRandom.nextInt(1_000_000)
        val qPreScroll2 = JSONObject.quote(preScrollKey2)
        val preScrollJs2 = """
          (function(){
            window[$qPreScroll2] = null;
            (async function(){
              const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
              const vw = window.innerWidth || 1080;
              for (let w = 0; w < 20; w++) {
                const hasC = Array.from(document.querySelectorAll('canvas')).some((c) => {
                  const r = c.getBoundingClientRect();
                  return Math.max(c.width || 0, r.width || 0) >= vw * 0.3 && Math.max(c.height || 0, r.height || 0) >= 200;
                });
                if (hasC) break;
                await sleep(250);
              }
              let lastH = 0, stable = 0;
              for (let s = 0; s < 40; s++) {
                const dh = Math.max(document.body ? document.body.scrollHeight : 0, document.documentElement ? document.documentElement.scrollHeight : 0);
                const step = Math.max(400, Math.floor((window.innerHeight || 900) * 0.8));
                const cur = window.scrollY || 0;
                const nxt = Math.min(cur + step, dh);
                window.scrollTo(0, nxt);
                await sleep(160);
                const nh = Math.max(document.body ? document.body.scrollHeight : 0, document.documentElement ? document.documentElement.scrollHeight : 0);
                if (nxt >= nh - (window.innerHeight || 900) - 20) {
                  if (nh <= lastH) { stable++; if (stable >= 3) break; } else { stable = 0; }
                }
                lastH = Math.max(lastH, nh);
              }
              window.scrollTo(0, 0);
              await sleep(160);
              window[$qPreScroll2] = '1';
            })();
            return '1';
          })()
        """.trimIndent()
        evalJsSync(wv, preScrollJs2, 10L)
        val scrollWaitEnd2 = System.currentTimeMillis() + 24_000L
        while (System.currentTimeMillis() < scrollWaitEnd2) {
          val doneFlag = evalJsSync(wv, "(function(){var v=window[$qPreScroll2];if(v){delete window[$qPreScroll2];return v;}return '';})()", 5L)
          if (!doneFlag.isNullOrEmpty()) break
          runCatching { Thread.sleep(150L) }
        }

        val scanJs = """
          (function(){
            const mainEl = document.querySelector('main, article, [role="main"], .reader, .chapter-content, .reading-content') || document.body;
            const chapContainers = mainEl ? Array.from(mainEl.querySelectorAll('[data-chapter], [data-chapter-id], [data-episode], .chapter-container, section.chapter, article.chapter')).filter((el) => el.querySelector('canvas')) : [];
            let currentChapterRoot = chapContainers.length > 1 ? chapContainers[0] : mainEl;
            const list = [];
            let crossOrigin = false;
            const vw = window.innerWidth || 1080;
            const vh = window.innerHeight || 1920;
            const minW = vw * 0.3;
            const collectScoped = (rootScope) => {
              const out = [];
              for (const c of document.querySelectorAll('canvas')) {
                const r = c.getBoundingClientRect();
                const st = getComputedStyle(c);
                const vis = st.display !== 'none' && st.visibility !== 'hidden' && parseFloat(st.opacity || '1') > 0.01;
                const w = Math.round(r.width || c.width || 0);
                const h = Math.round(r.height || c.height || 0);
                const isFixed = st.position === 'fixed';
                if (!vis || (isFixed && (w < vw * 0.45 || h < 400)) || w < minW || h < 200) continue;
                if (rootScope && !rootScope.contains(c)) continue;
                if (!c.dataset.rtCanvasKey) c.dataset.rtCanvasKey = 'cv_' + out.length;
                out.push({
                  key: c.dataset.rtCanvasKey,
                  top: r.top + (window.scrollY || 0),
                  left: r.left + (window.scrollX || 0),
                  width: w,
                  height: h
                });
              }
              return out;
            };
            let found = collectScoped(currentChapterRoot);
            if (found.length === 0 && currentChapterRoot !== document.body) {
              found = collectScoped(document.body);
            }
            for (const it of found) list.push(it);
            const nonReaderIframeRe = /(?:recaptcha|hcaptcha|turnstile|youtube\.com|youtu\.be|vimeo\.com|doubleclick|googlesyndication|googleads|facebook\.com|twitter\.com|x\.com|instagram\.com|tiktok\.com|disqus\.com)/i;
            for (const fr of document.querySelectorAll('iframe')) {
              const frR = fr.getBoundingClientRect();
              const frSt = getComputedStyle(fr);
              const frVis = frSt.display !== 'none' && frSt.visibility !== 'hidden' && parseFloat(frSt.opacity || '1') > 0.01;
              const frChrome = !!(fr.closest && fr.closest('header, footer, nav, aside'));
              const frStory = frVis && !frChrome && frR.width >= minW && frR.height >= 200;
              const frSrc = fr.getAttribute('src') || '';
              try {
                if (frSrc && new URL(frSrc, location.href).origin !== location.origin) {
                  if (frStory && !nonReaderIframeRe.test(frSrc)) crossOrigin = true;
                }
              } catch (_) {
                if (frStory && !nonReaderIframeRe.test(frSrc)) crossOrigin = true;
              }
            }
            if (list.length > 0) crossOrigin = false;
            list.sort((a, b) => (a.top - b.top) || (a.left - b.left));
            return JSON.stringify({ crossOrigin, vw, vh, dpr: window.devicePixelRatio || 1, items: list });
          })()
        """.trimIndent()
        val scanJson = runCatching { JSONObject(evalJsSync(wv, scanJs, 15L) ?: "{}") }.getOrDefault(JSONObject())
        android.util.Log.i("RtMagaCanvas", "runCanvasC2Pass canvases=${scanJson.optJSONArray("items")?.length() ?: 0} vw=${scanJson.optInt("vw", 0)} vh=${scanJson.optInt("vh", 0)} dpr=${scanJson.optDouble("dpr", 1.0)} crossOrigin=${scanJson.optBoolean("crossOrigin", false)}")
        if (scanJson.optBoolean("crossOrigin", false)) {
          invoke.resolve(JSObject().apply {
            put("crossOriginIframe", true)
            put("capExceeded", false)
            put("pages", JSArray())
            put("failedIndices", JSArray())
          })
          return@execute
        }

        val itemsArr = scanJson.optJSONArray("items") ?: org.json.JSONArray()
        val cssVpW = scanJson.optInt("vw", 1080).coerceAtLeast(200)
        val cssVpH = scanJson.optInt("vh", 1920).coerceAtLeast(200)
        val maxSliceH = args.maxSliceHeightPx.coerceIn(512, 8192)
        val overlapRatio = args.overlapRatio.coerceIn(0.05, 0.35)
        val settleInterval = args.settleIntervalMs.coerceIn(50L, 1000L)
        val settleMax = args.settleMaxWaitMs.coerceIn(200L, 10_000L)
        val blankRetry = args.blankRetry.coerceIn(1, 5)
        val bgPauseMaxMs = args.backgroundPauseMaxMin.coerceAtLeast(1L) * 60_000L
        val maxActiveMs = args.maxCaptureSeconds.coerceAtLeast(10L) * 1000L
        var activeMs = 0L
        var savedCount = 0
        var capExceeded = false
        var prevCanvasHash: Long? = null
        val pagesOut = JSArray()
        val failedOut = JSArray()
        val totalExpected = if (hasTargets) targetSet.size else itemsArr.length()
        if (totalExpected > 0) writeCanvasProgress(staging, 0, totalExpected, null)

        for (i in 0 until itemsArr.length()) {
          if (hasTargets && !targetSet.contains(i)) continue
          if (cancelledStagingDirs.contains(args.stagingDir)) {
            invoke.reject("cancelled")
            return@execute
          }
          if (!isProcessInForeground()) {
            writeCanvasProgress(staging, savedCount, totalExpected, "waiting for app")
            val waitStart = System.currentTimeMillis()
            while (!isProcessInForeground() && (System.currentTimeMillis() - waitStart) < bgPauseMaxMs) {
              if (cancelledStagingDirs.contains(args.stagingDir)) {
                invoke.reject("cancelled")
                return@execute
              }
              runCatching { Thread.sleep(500L) }
            }
            if (!isProcessInForeground()) {
              invoke.resolve(JSObject().apply {
                put("crossOriginIframe", false)
                put("capExceeded", false)
                put("backgroundStatus", "interrupted_timeout")
                put("pages", pagesOut)
                put("failedIndices", failedOut)
              })
              return@execute
            }
            writeCanvasProgress(staging, savedCount, totalExpected, null)
          }
          if (savedCount >= args.maxPages || activeMs >= maxActiveMs) {
            capExceeded = true
            failedOut.put(i)
            continue
          }

          val stepStartMs = System.currentTimeMillis()
          val item = itemsArr.getJSONObject(i)
          val elKey = item.optString("key", "cv_$i")
          val absTop = item.optDouble("top", 0.0)
          val cssW = item.optInt("width", 0)
          val cssH = item.optInt("height", 0)
          val qKey = JSONObject.quote(elKey)

          val hideOverlayJs = """
            (function(){
              let st = document.getElementById('__rtmaga_c2_hide_style');
              if (!st) {
                st = document.createElement('style');
                st.id = '__rtmaga_c2_hide_style';
                st.textContent = '[data-rt-c2-hidden="1"]{visibility:hidden!important;opacity:0!important;pointer-events:none!important;}';
                (document.head || document.documentElement).appendChild(st);
              }
              const target = document.querySelector('canvas[data-rt-canvas-key="' + $qKey + '"]');
              for (const el of document.querySelectorAll('*')) {
                if (el === target || (target && el.contains(target))) continue;
                const pos = getComputedStyle(el).position;
                if (pos === 'fixed' || pos === 'sticky') el.setAttribute('data-rt-c2-hidden', '1');
              }
              return '1';
            })()
          """.trimIndent()
          val restoreOverlayJs = """
            (function(){
              for (const el of document.querySelectorAll('[data-rt-c2-hidden="1"]')) el.removeAttribute('data-rt-c2-hidden');
              const st = document.getElementById('__rtmaga_c2_hide_style');
              if (st) st.remove();
              return '1';
            })()
          """.trimIndent()

          evalJsSync(wv, hideOverlayJs, 5L)
          var stitchedBmp: Bitmap? = null
          try {
            val viewW = wv.width.coerceIn(1, VIEWPORT_WIDTH_PX)
            val viewH = wv.height.coerceIn(1, VIEWPORT_HEIGHT_PX)
            val scaleX = viewW.toDouble() / cssVpW.toDouble()
            val scaleY = viewH.toDouble() / cssVpH.toDouble()
            val overlapCss = (cssVpH * overlapRatio).toInt().coerceAtLeast(1).coerceAtMost(cssVpH / 2)
            val targetPxW = (cssW * scaleX).toInt().coerceIn(1, VIEWPORT_WIDTH_PX * 2)
            val targetPxH = (cssH * scaleY).toInt().coerceIn(1, MAX_SLICE_HEIGHT_PX * 8)
            val destBmp = Bitmap.createBitmap(targetPxW, targetPxH, Bitmap.Config.ARGB_8888)
            stitchedBmp = destBmp
            val destCanvas = Canvas(destBmp)
            var coveredCss = 0
            var bandFailed = false

            while (coveredCss < cssH) {
              val scrollBandOffset = if (coveredCss == 0) {
                0
              } else {
                (coveredCss - overlapCss).coerceAtLeast(0).coerceAtMost((cssH - cssVpH).coerceAtLeast(0))
              }
              val scrollTargetY = (absTop + scrollBandOffset).toInt().coerceAtLeast(0)
              val rectRaw = evalJsSync(
                wv,
                "(function(){window.scrollTo(0,$scrollTargetY);var c=document.querySelector('canvas[data-rt-canvas-key=\"'+$qKey+'\"]');if(!c)return '';var r=c.getBoundingClientRect();return JSON.stringify({l:r.left,t:r.top,w:r.width,h:r.height,vw:window.innerWidth||$cssVpW,vh:window.innerHeight||$cssVpH});})()",
                5L,
              )
              runCatching { Thread.sleep(100L) }
              val rectObj = runCatching { JSONObject(rectRaw ?: "{}") }.getOrDefault(JSONObject())
              val rectW = rectObj.optDouble("w", 0.0)
              val rectH = rectObj.optDouble("h", 0.0)
              val curVw = rectObj.optDouble("vw", cssVpW.toDouble()).coerceAtLeast(200.0)
              val curVh = rectObj.optDouble("vh", cssVpH.toDouble()).coerceAtLeast(200.0)
              if (rectW <= 1.0 || rectH <= 1.0) {
                android.util.Log.i("RtMagaCanvas", "c2 idx=$i fail reason=rect_zero")
                bandFailed = true
                break
              }

              var settledCrop: Bitmap? = null
              var lastBandHash: Long? = null
              var blankCount = 0
              val settleEnd = System.currentTimeMillis() + settleMax
              while (System.currentTimeMillis() <= settleEnd) {
                val rawShot = drawWebViewSnapshot(wv)
                if (rawShot == null) {
                  blankCount += 1
                  if (blankCount >= blankRetry) break
                  runCatching { Thread.sleep(settleInterval) }
                  continue
                }
                val shotScaleX = rawShot.width.toDouble() / curVw
                val shotScaleY = rawShot.height.toDouble() / curVh
                val sx = (rectObj.optDouble("l", 0.0).coerceAtLeast(0.0) * shotScaleX).toInt().coerceIn(0, rawShot.width - 1)
                val sy = (rectObj.optDouble("t", 0.0).coerceAtLeast(0.0) * shotScaleY).toInt().coerceIn(0, rawShot.height - 1)
                val ex = ((rectObj.optDouble("l", 0.0) + rectW) * shotScaleX).toInt().coerceIn(sx + 1, rawShot.width)
                val ey = ((rectObj.optDouble("t", 0.0) + rectH) * shotScaleY).toInt().coerceIn(sy + 1, rawShot.height)
                val crop = Bitmap.createBitmap(rawShot, sx, sy, ex - sx, ey - sy)
                rawShot.recycle()
                val (hVal, isBlank) = bitmapFingerprintAndBlank(crop)
                if (isBlank) {
                  crop.recycle()
                  blankCount += 1
                  if (blankCount >= blankRetry) break
                  runCatching { Thread.sleep(settleInterval) }
                  continue
                }
                if (lastBandHash != null && lastBandHash == hVal) {
                  settledCrop?.recycle()
                  settledCrop = crop
                  break
                }
                settledCrop?.recycle()
                settledCrop = crop
                lastBandHash = hVal
                runCatching { Thread.sleep(settleInterval) }
              }

              val bandBmp = settledCrop
              if (bandBmp == null) {
                android.util.Log.i("RtMagaCanvas", "c2 idx=$i fail reason=band_blank")
                bandFailed = true
                break
              }
              val bandEndCss = (scrollBandOffset + cssVpH).coerceAtMost(cssH)
              val skipTopPx = ((coveredCss - scrollBandOffset).coerceAtLeast(0) * scaleY).toInt().coerceIn(0, bandBmp.height - 1)
              val copyH = (((bandEndCss - coveredCss).coerceAtLeast(1) * scaleY).toInt()).coerceIn(1, bandBmp.height - skipTopPx)
              val destY = (coveredCss * scaleY).toInt().coerceIn(0, targetPxH - 1)
              val copyW = bandBmp.width.coerceAtMost(targetPxW)
              val srcRect = android.graphics.Rect(0, skipTopPx, copyW, skipTopPx + copyH)
              val dstRect = android.graphics.Rect(0, destY, copyW, (destY + copyH).coerceAtMost(targetPxH))
              destCanvas.drawBitmap(bandBmp, srcRect, dstRect, null)
              bandBmp.recycle()
              coveredCss = bandEndCss
            }

            if (bandFailed) {
              failedOut.put(i)
            } else {
              val (wholeHash, wholeBlank) = bitmapFingerprintAndBlank(destBmp)
              val isDupOfPrev = prevCanvasHash != null && prevCanvasHash == wholeHash
              if (wholeBlank || isDupOfPrev) {
                android.util.Log.i("RtMagaCanvas", "c2 idx=$i fail reason=${if (wholeBlank) "whole_blank" else "dup_prev"}")
                failedOut.put(i)
              } else {
                prevCanvasHash = wholeHash
                var ySlice = 0
                var sIdx = 0
                var sliceFailed = false
                while (ySlice < targetPxH) {
                  if (savedCount >= args.maxPages) {
                    capExceeded = true
                    sliceFailed = true
                    break
                  }
                  val sh = (targetPxH - ySlice).coerceAtMost(maxSliceH)
                  val sliceBmp = if (targetPxH > maxSliceH) {
                    Bitmap.createBitmap(destBmp, 0, ySlice, targetPxW, sh)
                  } else {
                    destBmp
                  }
                  val savedFile = writeBitmapWithSizeThreshold(sliceBmp, staging, "c_c2_${i}_${sIdx}")
                  if (sliceBmp !== destBmp) sliceBmp.recycle()
                  if (savedFile == null) {
                    sliceFailed = true
                    break
                  }
                  savedCount += 1
                  writeCanvasProgress(staging, savedCount, totalExpected.coerceAtLeast(savedCount), null)
                  android.util.Log.i("RtMagaCanvas", "captured idx=$i slice=$sIdx method=C2 dims=${targetPxW}x${sh} bytes=${savedFile.length()}")
                  pagesOut.put(JSONObject().apply {
                    put("canvasIndex", i)
                    put("sliceIndex", sIdx)
                    put("absoluteTop", absTop + (ySlice.toDouble() / scaleY))
                    put("filePath", savedFile.absolutePath)
                    put("width", targetPxW)
                    put("height", sh)
                    put("byteLen", savedFile.length())
                    put("method", "c2")
                    put("contentHash", wholeHash.toString(16))
                    put("elementKey", elKey)
                  })
                  ySlice += sh
                  sIdx += 1
                }
                if (sliceFailed) failedOut.put(i)
              }
            }
          } catch (ex: Throwable) {
            android.util.Log.i("RtMagaCanvas", "c2 idx=$i fail reason=exception detail=${ex.message}")
            failedOut.put(i)
          } finally {
            stitchedBmp?.recycle()
            evalJsSync(wv, restoreOverlayJs, 5L)
            activeMs += (System.currentTimeMillis() - stepStartMs).coerceAtLeast(0L)
          }
        }

        invoke.resolve(JSObject().apply {
          put("crossOriginIframe", false)
          put("capExceeded", capExceeded)
          put("backgroundStatus", "active")
          put("pages", pagesOut)
          put("failedIndices", failedOut)
        })
      } catch (t: Throwable) {
        invoke.reject(t.message ?: "c2_pass_failed")
      } finally {
        cancelledStagingDirs.remove(args.stagingDir)
        wvRef?.let { w -> mainHandler.post { runCatching { w.setLayerType(View.LAYER_TYPE_NONE, null) } } }
        releaseManagedOffscreenWebView(forceDestroy = true)
        wvRef = null
        simpleWebPermit.release()
      }
    }
  }

  @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
  @Command
  fun runCanvasC1Pass(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(CanvasC1PassArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (args.url.isBlank() || parsedUri == null || !isPublicHttpUri(parsedUri) || args.stagingDir.isBlank()) {
      invoke.reject("invalid url or stagingDir")
      return
    }
    val isC1b = args.mode.equals("c1b", ignoreCase = true)
    val pageOrigin = buildOrigin(parsedUri)
    if (isC1b) {
      if (!pageOrigin.startsWith("https://") && !isDebugLoopbackUri(parsedUri)) {
        invoke.reject("c1b_requires_https")
        return
      }
      if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
        invoke.reject("document_start_script_unsupported")
        return
      }
    }

    ioExecutor.execute {
      if (!simpleWebPermit.tryAcquire(25, TimeUnit.SECONDS)) {
        invoke.reject("webview busy")
        return@execute
      }
      var wvRef: WebView? = null
      try {
        val staging = File(args.stagingDir)
        staging.mkdirs()
        val loaded = CountDownLatch(1)
        val initErr = AtomicReference<String?>(null)
        val rendererDied = AtomicBoolean(false)
        var restartsUsed = 0
        val effectiveUa = args.userAgent

        fun bindC1Client(targetWv: WebView, latch: CountDownLatch) {
          val settled = AtomicBoolean(false)
          targetWv.webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(
              view: WebView?,
              request: WebResourceRequest?,
            ): WebResourceResponse? {
              val req = request ?: return null
              val reqUri = req.url ?: return null
              if (shouldBlockResource(reqUri, pageOrigin)) {
                return WebResourceResponse("text/plain", "utf-8", 204, "No Content", emptyMap(), ByteArrayInputStream(ByteArray(0)))
              }
              if (isC1b && isC1bInterceptableImageRequest(req)) {
                val ua = runCatching { view?.settings?.userAgentString }.getOrNull().orEmpty().ifBlank { effectiveUa }
                return streamImageForC1bCors(reqUri, args.url, pageOrigin, ua)
              }
              return null
            }

            override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
              return shouldBlockOffscreenNavigation(request?.url, pageOrigin)
            }

            override fun onPageFinished(view: WebView?, url: String?) {
              val cur = url?.trim().orEmpty()
              if (cur.isEmpty() || cur.equals("about:blank", ignoreCase = true)) return
              muteOffscreenMedia(view)
              if (settled.compareAndSet(false, true)) {
                mainHandler.postDelayed({ latch.countDown() }, 1200L)
              }
            }

            override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
              rendererDied.set(true)
              initErr.set("render_process_gone")
              pooledOffscreenWebView = null
              latch.countDown()
              return true
            }
          }
        }

        mainHandler.post {
          try {
            val wv = acquireManagedOffscreenWebView(effectiveUa, freshInstance = isC1b)
            wvRef = wv
            if (isC1b) {
              WebViewCompat.addDocumentStartJavaScript(wv, buildC1bMinimalHookJs(), setOf(pageOrigin))
            }
            bindC1Client(wv, loaded)
            wv.loadUrl(args.url)
          } catch (t: Throwable) {
            initErr.set(t.message ?: "webview_init_failed")
            loaded.countDown()
          }
        }

        loaded.await(20, TimeUnit.SECONDS)
        if (initErr.get() == "render_process_gone") {
          var restartOk = false
          while (restartsUsed < RENDERER_RESTART_MAX) {
            restartsUsed += 1
            rendererDied.set(false)
            initErr.set(null)
            val retryLoaded = CountDownLatch(1)
            mainHandler.post {
              try {
                val fresh = acquireManagedOffscreenWebView(effectiveUa, freshInstance = true)
                wvRef = fresh
                if (isC1b) {
                  WebViewCompat.addDocumentStartJavaScript(fresh, buildC1bMinimalHookJs(), setOf(pageOrigin))
                }
                bindC1Client(fresh, retryLoaded)
                fresh.loadUrl(args.url)
              } catch (t: Throwable) {
                initErr.set(t.message ?: "webview_restart_failed")
                retryLoaded.countDown()
              }
            }
            retryLoaded.await(20, TimeUnit.SECONDS)
            if (initErr.get() == null && wvRef != null) {
              restartOk = true
              break
            }
          }
          if (!restartOk) {
            invoke.reject("renderer_crashed")
            return@execute
          }
        }
        val initWv = wvRef
        val loadErr = initErr.get()
        if (loadErr != null || initWv == null) {
          invoke.reject(loadErr ?: "webview_unavailable")
          return@execute
        }
        var wv: WebView = initWv

        val targetSet = HashSet<Int>()
        val hasTargets = !args.targetIndicesJson.isNullOrBlank()
        if (hasTargets) {
          runCatching {
            val arr = org.json.JSONArray(args.targetIndicesJson)
            for (i in 0 until arr.length()) targetSet.add(arr.getInt(i))
          }
        }

        fun runPreScrollAndScan(targetWv: WebView): JSONObject {
          val preScrollKey = "__rt_sc_" + secureRandom.nextInt(1_000_000)
          val qPreScroll = JSONObject.quote(preScrollKey)
          val preScrollJs = """
            (function(){
              window[$qPreScroll] = null;
              (async function(){
                const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
                const vw = window.innerWidth || 1080;
                for (let w = 0; w < 20; w++) {
                  const hasC = Array.from(document.querySelectorAll('canvas')).some((c) => {
                    const r = c.getBoundingClientRect();
                    return Math.max(c.width || 0, r.width || 0) >= vw * 0.3 && Math.max(c.height || 0, r.height || 0) >= 200;
                  });
                  if (hasC) break;
                  await sleep(250);
                }
                let lastH = 0, stable = 0;
                for (let s = 0; s < 40; s++) {
                  const dh = Math.max(document.body ? document.body.scrollHeight : 0, document.documentElement ? document.documentElement.scrollHeight : 0);
                  const step = Math.max(400, Math.floor((window.innerHeight || 900) * 0.8));
                  const cur = window.scrollY || 0;
                  const nxt = Math.min(cur + step, dh);
                  window.scrollTo(0, nxt);
                  await sleep(160);
                  const nh = Math.max(document.body ? document.body.scrollHeight : 0, document.documentElement ? document.documentElement.scrollHeight : 0);
                  if (nxt >= nh - (window.innerHeight || 900) - 20) {
                    if (nh <= lastH) { stable++; if (stable >= 3) break; } else { stable = 0; }
                  }
                  lastH = Math.max(lastH, nh);
                }
                window.scrollTo(0, 0);
                await sleep(160);
                window[$qPreScroll] = '1';
              })();
              return '1';
            })()
          """.trimIndent()
          evalJsSync(targetWv, preScrollJs, 10L)
          val scrollWaitEnd = System.currentTimeMillis() + 24_000L
          while (System.currentTimeMillis() < scrollWaitEnd) {
            if (rendererDied.get() || cancelledStagingDirs.contains(args.stagingDir)) break
            val doneFlag = evalJsSync(targetWv, "(function(){var v=window[$qPreScroll];if(v){delete window[$qPreScroll];return v;}return '';})()", 5L)
            if (!doneFlag.isNullOrEmpty()) break
            runCatching { Thread.sleep(150L) }
          }

          val scanJs = """
            (function(){
              const mainEl = document.querySelector('main, article, [role="main"], .reader, .chapter-content, .reading-content') || document.body;
              const chapContainers = mainEl ? Array.from(mainEl.querySelectorAll('[data-chapter], [data-chapter-id], [data-episode], .chapter-container, section.chapter, article.chapter')).filter((el) => el.querySelector('canvas')) : [];
              const currentChapterRoot = chapContainers.length > 1 ? chapContainers[0] : mainEl;
              const list = [];
              let crossOrigin = false;
              const vw = window.innerWidth || 1080;
              const minW = vw * 0.3;
              const addFromDoc = (doc, offY, offX, rootScope) => {
                const out = [];
                const els = doc.querySelectorAll('canvas');
                for (const c of els) {
                  const r = c.getBoundingClientRect();
                  const st = (doc.defaultView || window).getComputedStyle(c);
                  const vis = st.display !== 'none' && st.visibility !== 'hidden' && parseFloat(st.opacity || '1') > 0.01;
                  const w = Math.round(Math.max(c.width || 0, r.width || 0));
                  const h = Math.round(Math.max(c.height || 0, r.height || 0));
                  const isFixed = st.position === 'fixed';
                  if (!vis || (isFixed && (w < vw * 0.45 || h < 400)) || w < minW || h < 200) continue;
                  if (rootScope && !rootScope.contains(c)) continue;
                  const sy = (doc.defaultView || window).scrollY || 0;
                  const sx = (doc.defaultView || window).scrollX || 0;
                  if (!c.dataset.rtCanvasKey) c.dataset.rtCanvasKey = 'cv_' + (list.length + out.length);
                  out.push({
                    key: c.dataset.rtCanvasKey,
                    top: r.top + sy + offY,
                    left: r.left + sx + offX,
                    width: w,
                    height: h
                  });
                }
                return out;
              };
              let topFound = addFromDoc(document, 0, 0, currentChapterRoot);
              if (topFound.length === 0 && currentChapterRoot !== document.body) {
                topFound = addFromDoc(document, 0, 0, document.body);
              }
              for (const it of topFound) list.push(it);
              const nonReaderIframeRe = /(?:recaptcha|hcaptcha|turnstile|youtube\.com|youtu\.be|vimeo\.com|doubleclick|googlesyndication|googleads|facebook\.com|twitter\.com|x\.com|instagram\.com|tiktok\.com|disqus\.com)/i;
              for (const fr of document.querySelectorAll('iframe')) {
                const frR = fr.getBoundingClientRect();
                const frSt = getComputedStyle(fr);
                const frVis = frSt.display !== 'none' && frSt.visibility !== 'hidden' && parseFloat(frSt.opacity || '1') > 0.01;
                const frChrome = !!(fr.closest && fr.closest('header, footer, nav, aside'));
                const frStory = frVis && !frChrome && frR.width >= minW && frR.height >= 200;
                const frSrc = fr.getAttribute('src') || '';
                try {
                  if (frSrc && new URL(frSrc, location.href).origin !== location.origin) {
                    if (frStory && !nonReaderIframeRe.test(frSrc)) crossOrigin = true;
                    continue;
                  }
                  const idoc = fr.contentDocument;
                  if (idoc && idoc.body) {
                    const sub = addFromDoc(idoc, frR.top + (window.scrollY || 0), frR.left + (window.scrollX || 0), idoc.body);
                    for (const it of sub) list.push(it);
                  }
                } catch (_) {
                  if (frStory && !nonReaderIframeRe.test(frSrc)) crossOrigin = true;
                }
              }
              if (list.length > 0) crossOrigin = false;
              list.sort((a, b) => (a.top - b.top) || (a.left - b.left));
              window.__rtC1OrderedCanvases = list;
              return JSON.stringify({ crossOrigin, count: list.length, items: list });
            })()
          """.trimIndent()
          val scanRaw = evalJsSync(targetWv, scanJs, 15L) ?: "{}"
          return runCatching { JSONObject(scanRaw) }.getOrDefault(JSONObject())
        }

        val scanJson = runPreScrollAndScan(wv)
        android.util.Log.i("RtMagaCanvas", "runCanvasC1Pass mode=${if (isC1b) "c1b" else "c1"} canvases=${scanJson.optInt("count", 0)} crossOrigin=${scanJson.optBoolean("crossOrigin", false)}")
        val crossOriginIframe = scanJson.optBoolean("crossOrigin", false)
        if (crossOriginIframe) {
          invoke.resolve(JSObject().apply {
            put("crossOriginIframe", true)
            put("capExceeded", false)
            put("pages", JSArray())
            put("failures", JSArray())
          })
          return@execute
        }

        var itemsArr = scanJson.optJSONArray("items") ?: org.json.JSONArray()
        val pagesOut = JSArray()
        val failuresOut = JSArray()
        val startedMs = System.currentTimeMillis()
        val maxMs = args.maxCaptureSeconds.coerceAtLeast(10L) * 1000L
        val maxPages = args.maxPages.coerceAtLeast(1)
        var savedCount = 0
        var capExceeded = false

        val scrollMetaRaw = evalJsSync(
          wv,
          "(function(){var dh=Math.max(document.body?document.body.scrollHeight:0,document.documentElement?document.documentElement.scrollHeight:0);return JSON.stringify({dh:dh,vh:window.innerHeight||1920});})()",
          5L,
        ) ?: "{}"
        val scrollMeta = runCatching { JSONObject(scrollMetaRaw) }.getOrDefault(JSONObject())
        val docScrollH = scrollMeta.optInt("dh", 0)
        val winVpH = scrollMeta.optInt("vh", 1920).coerceAtLeast(200)
        val isSingleReusedCandidate = !hasTargets && itemsArr.length() == 1 && docScrollH > (winVpH + 200)
        val totalPasses = if (isSingleReusedCandidate) {
          ((docScrollH.toDouble() / (winVpH * 0.85)).toInt() + 1).coerceIn(1, maxPages)
        } else {
          itemsArr.length()
        }
        if (!hasTargets && !isSingleReusedCandidate && totalPasses > 0) {
          writeCanvasProgress(staging, 0, totalPasses, null)
        }
        var lastReusedHash = ""
        var reusedCapturedAny = false

        var i = 0
        while (i < totalPasses) {
          if (cancelledStagingDirs.contains(args.stagingDir)) {
            invoke.reject("cancelled")
            return@execute
          }
          if (rendererDied.get()) {
            if (restartsUsed >= RENDERER_RESTART_MAX) {
              android.util.Log.w("RtMagaCanvas", "renderer crashed mid-capture at idx=$i restarts=$restartsUsed limit exceeded")
              invoke.reject("renderer_crashed")
              return@execute
            }
            restartsUsed += 1
            rendererDied.set(false)
            initErr.set(null)
            android.util.Log.w("RtMagaCanvas", "renderer died mid-capture at idx=$i restarting attempt=$restartsUsed")
            val midLatch = CountDownLatch(1)
            mainHandler.post {
              try {
                val fresh = acquireManagedOffscreenWebView(effectiveUa, freshInstance = true)
                wvRef = fresh
                if (isC1b) {
                  WebViewCompat.addDocumentStartJavaScript(fresh, buildC1bMinimalHookJs(), setOf(pageOrigin))
                }
                bindC1Client(fresh, midLatch)
                fresh.loadUrl(args.url)
              } catch (t: Throwable) {
                initErr.set(t.message ?: "webview_restart_failed")
                midLatch.countDown()
              }
            }
            midLatch.await(20, TimeUnit.SECONDS)
            val restarted = wvRef
            if (initErr.get() != null || restarted == null) {
              invoke.reject("renderer_crashed")
              return@execute
            }
            wv = restarted
            val rescanned = runPreScrollAndScan(restarted)
            itemsArr = rescanned.optJSONArray("items") ?: itemsArr
            continue
          }
          if (hasTargets && !targetSet.contains(i)) {
            i += 1
            continue
          }
          if (savedCount >= maxPages || (System.currentTimeMillis() - startedMs) >= maxMs) {
            capExceeded = true
            failuresOut.put(JSONObject().apply {
              put("canvasIndex", i)
              put("reason", "other")
              put("detail", "capture_cap_exceeded")
            })
            i += 1
            continue
          }
          val item = if (isSingleReusedCandidate) itemsArr.getJSONObject(0) else itemsArr.getJSONObject(i)
          val elKey = item.optString("key", "cv_$i")
          val reusedScrollY = if (isSingleReusedCandidate) (i * (winVpH * 0.85)).toInt() else -1
          val absTop = if (isSingleReusedCandidate) reusedScrollY.toDouble() else item.optDouble("top", 0.0)
          val randBytes = ByteArray(12)
          secureRandom.nextBytes(randBytes)
          val handlePrefix = "__rt_p_" + randBytes.joinToString("") { "%02x".format(it) }
          val qKey = JSONObject.quote(elKey)
          val qPrefix = JSONObject.quote(handlePrefix)
          val settleInterval = args.settleIntervalMs.coerceIn(50L, 1000L)
          val settleMax = args.settleMaxWaitMs.coerceIn(200L, 10_000L)
          val blankRetry = args.blankRetry.coerceIn(1, 5)

          if (isSingleReusedCandidate) {
            evalJsSync(wv, "(function(){window.scrollTo(0,$reusedScrollY);return '1';})()", 5L)
            runCatching { Thread.sleep(settleInterval) }
          }

          val probeOnlyJs = """
            (function(){
              const findEl = (k) => {
                let el = document.querySelector('canvas[data-rt-canvas-key="' + k + '"]');
                if (el) return el;
                for (const fr of document.querySelectorAll('iframe')) {
                  try {
                    const idoc = fr.contentDocument;
                    if (idoc) {
                      el = idoc.querySelector('canvas[data-rt-canvas-key="' + k + '"]');
                      if (el) return el;
                    }
                  } catch (_) {}
                }
                return null;
              };
              const c = findEl($qKey);
              if (!c) return JSON.stringify({ ok: false, reason: 'other', detail: 'canvas_missing' });
              if (${if (isSingleReusedCandidate) "false" else "true"}) {
                try { c.scrollIntoView({ block: 'center', behavior: 'instant' }); } catch (_) {}
              }
              const cw = c.width || 0;
              const ch = c.height || 0;
              if (cw <= 0 || ch <= 0) return JSON.stringify({ ok: false, reason: 'blank', detail: 'zero_dimensions' });
              const probe = document.createElement('canvas');
              probe.width = 32; probe.height = 32;
              const pctx = probe.getContext('2d');
              if (!pctx) return JSON.stringify({ ok: true, hash: 'no_ctx' });
              try {
                pctx.drawImage(c, 0, 0, 32, 32);
                const d = pctx.getImageData(0, 0, 32, 32).data;
                let allZero = true;
                let uniform = true;
                const r0 = d[0], g0 = d[1], b0 = d[2], a0 = d[3];
                let h = 2166136261 >>> 0;
                for (let p = 0; p < d.length; p += 4) {
                  if (d[p + 3] > 2) allZero = false;
                  if (d[p] !== r0 || d[p + 1] !== g0 || d[p + 2] !== b0 || d[p + 3] !== a0) uniform = false;
                  h ^= d[p] ^ (d[p + 1] << 8) ^ (d[p + 2] << 16);
                  h = Math.imul(h, 16777619) >>> 0;
                }
                if (allZero || uniform) return JSON.stringify({ ok: false, reason: 'blank', detail: 'blank_canvas' });
                return JSON.stringify({ ok: true, hash: h.toString(16) });
              } catch (e) {
                return JSON.stringify({ ok: false, reason: 'tainted', detail: 'security_error' });
              }
            })()
          """.trimIndent()

          var settledHash = ""
          var probeFail: JSONObject? = null
          var lastHash = ""
          val settleDeadline = System.currentTimeMillis() + settleMax
          var blankTries = 0
          while (System.currentTimeMillis() <= settleDeadline) {
            if (rendererDied.get() || cancelledStagingDirs.contains(args.stagingDir)) break
            val probeRawOpt = evalJsSync(wv, probeOnlyJs, 8L)
            if (probeRawOpt == null) {
              runCatching { Thread.sleep(350L) }
              if (rendererDied.get()) break
            }
            val probeRaw = probeRawOpt ?: "{}"
            val probeObj = runCatching { JSONObject(probeRaw) }.getOrDefault(JSONObject())
            if (probeObj.optBoolean("ok", false)) {
              probeFail = null
              val curHash = probeObj.optString("hash", "")
              if (curHash.isNotEmpty() && curHash == lastHash) {
                settledHash = curHash
                break
              }
              lastHash = curHash
              settledHash = curHash
              runCatching { Thread.sleep(settleInterval) }
            } else {
              val rsn = probeObj.optString("reason", "other")
              probeFail = probeObj
              if (rsn == "blank" && blankTries < blankRetry) {
                blankTries += 1
                runCatching { Thread.sleep(settleInterval) }
                continue
              }
              break
            }
          }
          if (rendererDied.get()) {
            continue
          }

          if (probeFail != null) {
            if (isSingleReusedCandidate && reusedCapturedAny) {
              i += 1
              continue
            }
            val rsn = probeFail.optString("reason", "other")
            android.util.Log.i("RtMagaCanvas", "c1 idx=$i mode=${if (isC1b) "c1b" else "c1"} fail reason=$rsn detail=${probeFail.optString("detail", "")}")
            failuresOut.put(JSONObject().apply {
              put("canvasIndex", i)
              put("reason", rsn)
              put("detail", probeFail.optString("detail", "capture_failed"))
            })
            if (isSingleReusedCandidate) break
            i += 1
            continue
          }

          if (isSingleReusedCandidate && settledHash.isNotEmpty() && settledHash == lastReusedHash) {
            i += 1
            continue
          }

          val captureOneJs = """
            (function(){
              const findEl = (k) => {
                let el = document.querySelector('canvas[data-rt-canvas-key="' + k + '"]');
                if (el) return el;
                for (const fr of document.querySelectorAll('iframe')) {
                  try {
                    const idoc = fr.contentDocument;
                    if (idoc) {
                      el = idoc.querySelector('canvas[data-rt-canvas-key="' + k + '"]');
                      if (el) return el;
                    }
                  } catch (_) {}
                }
                return null;
              };
              const c = findEl($qKey);
              if (!c) return JSON.stringify({ ok: false, reason: 'other', detail: 'canvas_missing' });
              const cw = c.width || 0;
              const ch = c.height || 0;
              if (cw <= 0 || ch <= 0) return JSON.stringify({ ok: false, reason: 'blank', detail: 'zero_dimensions' });
              const encodeCanvasAsync = async (srcCanvas) => {
                const readBlobBytes = async (mime, quality) => {
                  const blob = await new Promise((resolve) => {
                    let done = false;
                    const timer = setTimeout(() => { if (!done) { done = true; resolve(null); } }, 3000);
                    try {
                      if (typeof srcCanvas.toBlob !== 'function') { clearTimeout(timer); done = true; return resolve(null); }
                      srcCanvas.toBlob((b) => { if (!done) { clearTimeout(timer); done = true; resolve(b); } }, mime, quality);
                    } catch (_) {
                      if (!done) { clearTimeout(timer); done = true; resolve(null); }
                    }
                  });
                  if (blob && blob.size > 0) {
                    const ab = await blob.arrayBuffer();
                    return new Uint8Array(ab);
                  }
                  try {
                    const dataUrl = quality !== undefined ? srcCanvas.toDataURL(mime, quality) : srcCanvas.toDataURL(mime);
                    if (!dataUrl || !dataUrl.startsWith('data:image/')) return null;
                    const b64 = dataUrl.split(',')[1] || '';
                    const bin = atob(b64);
                    const arr = new Uint8Array(bin.length);
                    for (let k = 0; k < bin.length; k++) arr[k] = bin.charCodeAt(k);
                    return arr;
                  } catch (_) {
                    return null;
                  }
                };
                let outBytes = await readBlobBytes('image/png');
                if (!outBytes || outBytes.length === 0) return { err: 'tainted' };
                let ext = 'png';
                if (outBytes.length > $PNG_TO_WEBP_THRESHOLD_BYTES) {
                  const webpBytes = await readBlobBytes('image/webp', 0.95);
                  if (webpBytes && webpBytes.length > 0) {
                    outBytes = webpBytes;
                    ext = 'webp';
                  }
                }
                return { bytes: outBytes, ext };
              };
              const resKey = $qPrefix + '_res';
              window[resKey] = null;
              (async () => {
                try {
                  const slices = [];
                  const maxH = $MAX_SLICE_HEIGHT_PX;
                  let yOff = 0;
                  let sIdx = 0;
                  while (yOff < ch) {
                    const sh = Math.min(maxH, ch - yOff);
                    let target = c;
                    if (ch > maxH) {
                      const tmp = document.createElement('canvas');
                      tmp.width = cw; tmp.height = sh;
                      const tctx = tmp.getContext('2d');
                      if (!tctx) { window[resKey] = JSON.stringify({ ok: false, reason: 'other', detail: 'slice_ctx_failed' }); return; }
                      try { tctx.drawImage(c, 0, yOff, cw, sh, 0, 0, cw, sh); } catch (_) { window[resKey] = JSON.stringify({ ok: false, reason: 'tainted', detail: 'slice_tainted' }); return; }
                      target = tmp;
                    }
                    const enc = await encodeCanvasAsync(target);
                    if (enc.err) { window[resKey] = JSON.stringify({ ok: false, reason: enc.err, detail: 'encode_failed' }); return; }
                    const hName = $qPrefix + '_' + sIdx;
                    (function(buf, name){
                      window[name] = function(off, len) {
                        if (off < 0 || off >= buf.length) { delete window[name]; return ''; }
                        const end = Math.min(buf.length, off + len);
                        const sub = buf.subarray(off, end);
                        let s = '';
                        const step = 0x8000;
                        for (let p = 0; p < sub.length; p += step) s += String.fromCharCode.apply(null, sub.subarray(p, p + step));
                        if (end >= buf.length) delete window[name];
                        return btoa(s);
                      };
                    })(enc.bytes, hName);
                    slices.push({ sliceIndex: sIdx, handle: hName, totalBytes: enc.bytes.length, width: cw, height: sh, ext: enc.ext });
                    yOff += sh;
                    sIdx++;
                  }
                  window[resKey] = JSON.stringify({ ok: true, hash: ${JSONObject.quote(settledHash)}, slices });
                } catch (err) {
                  window[resKey] = JSON.stringify({ ok: false, reason: 'other', detail: String(err || 'async_err') });
                }
              })();
              return resKey;
            })()
          """.trimIndent()

          val resKey = evalJsSync(wv, captureOneJs, 10L)
          if (resKey == null) {
            runCatching { Thread.sleep(350L) }
          }
          if (rendererDied.get()) {
            continue
          }
          var resRaw = "{}"
          if (!resKey.isNullOrBlank()) {
            val qResKey = JSONObject.quote(resKey)
            val waitEnd = System.currentTimeMillis() + 45_000L
            while (System.currentTimeMillis() < waitEnd) {
              if (rendererDied.get() || cancelledStagingDirs.contains(args.stagingDir)) break
              val polled = evalJsSync(wv, "(function(){var v=window[$qResKey];if(v!=null){delete window[$qResKey];return v;}return '';})()", 5L)
              if (polled == null) {
                runCatching { Thread.sleep(350L) }
                if (rendererDied.get()) break
              }
              if (!polled.isNullOrEmpty()) {
                resRaw = polled
                break
              }
              runCatching { Thread.sleep(40L) }
            }
          }
          if (rendererDied.get()) {
            continue
          }
          val out = runCatching { JSONObject(resRaw) }.getOrDefault(JSONObject())
          if (!out.optBoolean("ok", false)) {
            val rsn = out.optString("reason", "other")
            android.util.Log.i("RtMagaCanvas", "c1 idx=$i mode=${if (isC1b) "c1b" else "c1"} encode fail reason=$rsn detail=${out.optString("detail", "")}")
            failuresOut.put(JSONObject().apply {
              put("canvasIndex", i)
              put("reason", rsn)
              put("detail", out.optString("detail", "capture_failed"))
            })
            if (isSingleReusedCandidate && !reusedCapturedAny) break
            i += 1
            continue
          }

          val contentHash = out.optString("hash", settledHash)
          if (isSingleReusedCandidate) {
            lastReusedHash = contentHash
            reusedCapturedAny = true
          }
          val slicesArr = out.optJSONArray("slices") ?: org.json.JSONArray()
          var allPulled = true
          for (s in 0 until slicesArr.length()) {
            if (savedCount >= maxPages) {
              capExceeded = true
              break
            }
            val sl = slicesArr.getJSONObject(s)
            val sIdx = sl.optInt("sliceIndex", s)
            val handle = sl.optString("handle", "")
            val totalBytes = sl.optInt("totalBytes", 0)
            val ext = sl.optString("ext", "png")
            val outFile = File(staging, "c_${if (isC1b) "c1b" else "c1"}_${i}_${sIdx}.$ext")
            if (pullChunkedHandleToFile(wv, handle, totalBytes, outFile)) {
              savedCount += 1
              val reportedTotal = if (isSingleReusedCandidate) null else totalPasses.coerceAtLeast(savedCount)
              writeCanvasProgress(staging, savedCount, reportedTotal, null)
              android.util.Log.i("RtMagaCanvas", "captured idx=$i slice=$sIdx method=${if (isC1b) "C1b" else "C1"} dims=${sl.optInt("width", 0)}x${sl.optInt("height", 0)} bytes=${outFile.length()}")
              pagesOut.put(JSONObject().apply {
                put("canvasIndex", i)
                put("sliceIndex", sIdx)
                put("absoluteTop", absTop + (sIdx * MAX_SLICE_HEIGHT_PX).toDouble())
                put("filePath", outFile.absolutePath)
                put("width", sl.optInt("width", 0))
                put("height", sl.optInt("height", 0))
                put("byteLen", outFile.length())
                put("method", if (isC1b) "c1b" else "c1")
                put("contentHash", contentHash)
                put("elementKey", elKey)
              })
            } else {
              allPulled = false
            }
          }
          if (!allPulled) {
            runCatching { Thread.sleep(350L) }
            if (rendererDied.get()) {
              continue
            }
            failuresOut.put(JSONObject().apply {
              put("canvasIndex", i)
              put("reason", "other")
              put("detail", "chunk_transfer_failed")
            })
          }
          i += 1
        }

        invoke.resolve(JSObject().apply {
          put("crossOriginIframe", false)
          put("capExceeded", capExceeded)
          put("pages", pagesOut)
          put("failures", failuresOut)
        })
      } catch (t: Throwable) {
        invoke.reject(t.message ?: "c1_pass_failed")
      } finally {
        cancelledStagingDirs.remove(args.stagingDir)
        releaseManagedOffscreenWebView(forceDestroy = isC1b)
        wvRef = null
        simpleWebPermit.release()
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
