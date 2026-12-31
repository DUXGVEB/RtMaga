package com.rtmaga.reader

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.app.Dialog
import android.content.Context
import android.content.pm.ActivityInfo
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.text.TextPaint
import android.text.TextUtils
import android.util.Base64
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.PixelCopy
import android.view.View
import android.view.ViewConfiguration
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
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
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
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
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
  var timeoutMs: Long = 13_000L
  var stagingDir: String = ""
  var hookEnabled: Boolean = false
  var noCache: Boolean = false
  var slowScroll: Boolean = false
  var stabilityWaitMs: Long = 100L
}

@Keep
@InvokeArg
class PollExtractArgs {
  var sessionId: String = ""
  var waitMs: Long = 100L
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
  var lightweight: Boolean = false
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
  var doneLabel: String = "Done"
}

@Keep
@InvokeArg
class LoginSessionArgs {
  var url: String = ""
  var closeLabel: String = "Close"
  var doneLabel: String = "Done"
  var httpsOnlyNotice: String = "Only HTTPS links are allowed for login."
  var googleBlockedNotice: String = "Google sign-in is blocked in embedded WebView. Use another sign-in method."
  var offlineNotice: String = "Network connection lost. Check your internet and try again."
}

@Keep
@InvokeArg
class ClearWebLoginArgs {
  var domain: String = ""
  var clearAll: Boolean = false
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
  var translateLabel: String = "AI"
  var translatingLabel: String = "Translating..."
  var translateOnLabel: String = "AI Translate"
  var noTextLabel: String = "No text"
}

@Keep
@InvokeArg
class UpdateReaderWebViewOverlayArgs {
  var sessionId: String = ""
  var seq: Long = 0L
  var renderJson: String? = null
  var statusText: String = ""
  var errorText: String? = null
}

@Keep
@InvokeArg
class ResumeReaderWebViewArgs {
  var sessionId: String = ""
  var retranslateNow: Boolean = false
}

@Keep
@InvokeArg
class TargetPickerArgs {
  var url: String = ""
  var userAgent: String = ""
  var targetKey: String = ""
  var targetLabel: String = ""
  var requiredCount: Int = 1
  var browseLabel: String = "Browse"
  var selectLabel: String = "Select"
  var confirmTitle: String = "Confirm?"
  var confirmOkLabel: String = "Confirm"
  var confirmCancelLabel: String = "Cancel"
  var doneLabel: String = "Done"
  var cancelLabel: String = "Cancel"
}

@Keep
@InvokeArg
class CanvasC1PassArgs {
  var url: String = ""
  var userAgent: String = ""
  var mode: String = "c1"
  var targetIndicesJson: String? = null
  var stagingDir: String = ""
  var settleIntervalMs: Long = 100L
  var settleMaxWaitMs: Long = 1500L
  var blankRetry: Int = 3
  var maxPages: Int = 300
  var maxCaptureSeconds: Long = 24L
}

@Keep
@InvokeArg
class CanvasC2PassArgs {
  var url: String = ""
  var userAgent: String = ""
  var targetIndicesJson: String? = null
  var stagingDir: String = ""
  var settleIntervalMs: Long = 100L
  var settleMaxWaitMs: Long = 1500L
  var blankRetry: Int = 3
  var overlapRatio: Double = 0.1
  var maxSliceHeightPx: Int = 4096
  var maxPages: Int = 300
  var maxCaptureSeconds: Long = 24L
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
    val terminalQueued: AtomicBoolean = AtomicBoolean(false),
    val canvasStreamed: AtomicInteger = AtomicInteger(0),
    val nextEmittedIndex: AtomicInteger = AtomicInteger(0),
    val pendingWrites: AtomicInteger = AtomicInteger(0),
    val xhrCount: AtomicInteger = AtomicInteger(0),
    @Volatile var webView: WebView? = null,
    @Volatile var userAgent: String = "",
    @Volatile var proxyApplied: Boolean = false,
    @Volatile var watchdog: Runnable? = null,
    @Volatile var pendingDriverTask: Runnable? = null,
    @Volatile var extractionStarted: Boolean = false,
    val corsProxyHosts: ConcurrentHashMap.KeySetView<String, Boolean> = ConcurrentHashMap.newKeySet(),
    val capturedImageUrls: MutableList<String> = java.util.Collections.synchronizedList(mutableListOf()),
  )

  private data class ActiveReaderTranslateSession(
    val sessionId: String,
    val applyOverlay: (Long, String?, String, String?) -> Unit,
    val resumeFromSettings: (Boolean) -> Unit,
  )

  private data class OverlayBubble(
    val maskX: Float,
    val maskY: Float,
    val maskW: Float,
    val maskH: Float,
    val maskRx: Float,
    val maskFill: Int,
    val boxX: Float,
    val boxY: Float,
    val boxW: Float,
    val boxH: Float,
    val lines: List<String>,
    val fontPx: Float,
    val lineHeight: Float,
    val alignLeft: Boolean,
    val color: Int,
    val stroke: Int,
    val strokePx: Float,
  )

  private class WebViewTranslateOverlayView(context: Context) : View(context) {
    private var bubbles: List<OverlayBubble> = emptyList()
    private val maskRect = RectF()
    private val maskPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val strokePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
      style = Paint.Style.STROKE
      strokeJoin = Paint.Join.ROUND
      typeface = Typeface.DEFAULT_BOLD
    }
    private val fillPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
      style = Paint.Style.FILL
      typeface = Typeface.DEFAULT_BOLD
    }

    init {
      isClickable = false
      isFocusable = false
      isFocusableInTouchMode = false
      setBackgroundColor(Color.TRANSPARENT)
    }

    fun hasContent(): Boolean = bubbles.isNotEmpty()

    fun clear() {
      if (bubbles.isNotEmpty()) {
        bubbles = emptyList()
        invalidate()
      }
    }

    fun setRenderJson(raw: String?) {
      if (raw.isNullOrBlank()) {
        clear()
        return
      }
      val parsed = runCatching {
        val root = JSONObject(raw)
        val layers = root.optJSONArray("layers") ?: JSONArray()
        val out = ArrayList<OverlayBubble>(layers.length())
        for (i in 0 until layers.length()) {
          val layer = layers.optJSONObject(i) ?: continue
          val mask = layer.optJSONObject("mask") ?: continue
          val tBox = layer.optJSONObject("textBox") ?: continue
          val linesArr = layer.optJSONArray("lines") ?: continue
          if (linesArr.length() == 0) continue
          val lines = ArrayList<String>(linesArr.length())
          for (li in 0 until linesArr.length()) {
            lines.add(linesArr.optString(li, ""))
          }
          out.add(
            OverlayBubble(
              maskX = mask.optDouble("x", 0.0).toFloat(),
              maskY = mask.optDouble("y", 0.0).toFloat(),
              maskW = mask.optDouble("w", 0.0).toFloat(),
              maskH = mask.optDouble("h", 0.0).toFloat(),
              maskRx = mask.optDouble("rx", 0.01).toFloat(),
              maskFill = runCatching { Color.parseColor(mask.optString("fill", "#FFFFFF")) }
                .getOrDefault(Color.WHITE),
              boxX = tBox.optDouble("x", 0.0).toFloat(),
              boxY = tBox.optDouble("y", 0.0).toFloat(),
              boxW = tBox.optDouble("w", 0.0).toFloat(),
              boxH = tBox.optDouble("h", 0.0).toFloat(),
              lines = lines,
              fontPx = layer.optDouble("fontPx", 18.0).toFloat(),
              lineHeight = layer.optDouble("lineHeight", 1.22).toFloat().coerceAtLeast(1.08f),
              alignLeft = layer.optString("align", "center").equals("left", ignoreCase = true),
              color = runCatching { Color.parseColor(layer.optString("color", "#111111")) }
                .getOrDefault(Color.BLACK),
              stroke = runCatching { Color.parseColor(layer.optString("stroke", "#FFFFFF")) }
                .getOrDefault(Color.WHITE),
              strokePx = layer.optDouble("strokePx", 2.0).toFloat(),
            ),
          )
        }
        out
      }.getOrElse { emptyList() }
      bubbles = parsed
      invalidate()
    }

    override fun onDraw(canvas: Canvas) {
      super.onDraw(canvas)
      val items = bubbles
      if (items.isEmpty() || width <= 0 || height <= 0) return
      val w = width.toFloat()
      val h = height.toFloat()
      val scale = w / 1000f
      for (item in items) {
        val rx = item.maskRx * w
        maskRect.set(
          item.maskX * w,
          item.maskY * h,
          (item.maskX + item.maskW) * w,
          (item.maskY + item.maskH) * h,
        )
        maskPaint.color = item.maskFill
        canvas.drawRoundRect(maskRect, rx, rx, maskPaint)

        val bx = item.boxX * w
        val by = item.boxY * h
        val bw = (item.boxW * w).coerceAtLeast(16f)
        val bh = (item.boxH * h).coerceAtLeast(16f)
        var fontPx = (item.fontPx * scale).coerceAtLeast(9f)
        fillPaint.textSize = fontPx
        var maxLineW = 0f
        for (line in item.lines) {
          maxLineW = max(maxLineW, fillPaint.measureText(line))
        }
        if (maxLineW > bw * 0.96f && maxLineW > 0f) {
          fontPx = (fontPx * (bw * 0.96f / maxLineW)).coerceAtLeast(8f)
        }
        val maxFontForH = (bh * 0.96f) / (item.lines.size.toFloat() * item.lineHeight)
        if (fontPx > maxFontForH) {
          fontPx = maxFontForH.coerceAtLeast(8f)
        }
        val lineHeightPx = fontPx * item.lineHeight
        val align = if (item.alignLeft) Paint.Align.LEFT else Paint.Align.CENTER
        strokePaint.textAlign = align
        strokePaint.textSize = fontPx
        strokePaint.strokeWidth = (item.strokePx * scale).coerceAtLeast(1.5f)
        strokePaint.color = item.stroke
        fillPaint.textAlign = align
        fillPaint.textSize = fontPx
        fillPaint.color = item.color

        val tx = if (item.alignLeft) bx + fontPx * 0.2f else bx + bw * 0.5f
        val cy = by + bh * 0.5f
        val totalH = item.lines.size * lineHeightPx
        var baseline = cy - totalH * 0.5f + fontPx * 0.85f
        canvas.save()
        canvas.clipRect(bx, by, bx + bw, by + bh)
        for (line in item.lines) {
          if (line.isNotEmpty()) {
            canvas.drawText(line, tx, baseline, strokePaint)
            canvas.drawText(line, tx, baseline, fillPaint)
          }
          baseline += lineHeightPx
        }
        canvas.restore()
      }
    }
  }

  companion object {
    private const val READER_TRANSLATE_JS_BRIDGE = "RtMagaReaderTranslate"
    private const val READER_TRANSLATE_SETTLE_MS = 700L
    private const val READER_TRANSLATE_MAX_CAPTURE_WIDTH = 1280
    private val activeReaderTranslate = AtomicReference<ActiveReaderTranslateSession?>(null)
    private val readerTranslateSessionSeq = AtomicInteger(0)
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
    private const val INTERCEPT_FETCH_TIMEOUT_MS = 8_000
    private const val INTERCEPT_MAX_IMAGE_BYTES = 20L * 1024L * 1024L
    private const val MAX_SLICE_HEIGHT_PX = 4096
    private const val PNG_TO_WEBP_THRESHOLD_BYTES = 5 * 1024 * 1024
    private const val OFFSCREEN_WEBVIEW_IDLE_MS = 30_000L
    private const val RENDERER_RESTART_MAX = 1
    private val secureRandom = SecureRandom()

    private val sessionLock = ReentrantLock()
    const val PORTRAIT_LOCK_JS: String = """(function(){try{if(window.screen&&window.screen.orientation){Object.defineProperty(window.screen.orientation,'lock',{configurable:true,value:function(){return Promise.reject(new DOMException('Portrait locked','NotSupportedError'));}});}if(window.screen){window.screen.lockOrientation=function(){return false;};window.screen.mozLockOrientation=function(){return false;};window.screen.webkitLockOrientation=function(){return false;};}}catch(_){}})();"""
    private val activeSession = AtomicReference<SessionHandle?>(null)
    private val activeInteractiveDismiss = AtomicReference<(() -> Unit)?>(null)
    private val activeTargetPickerDismiss = AtomicReference<(() -> Unit)?>(null)
    private val activeChallengeByHost = ConcurrentHashMap<String, CompletableFuture<JSONObject>>()
    private val activeLoginByHost = ConcurrentHashMap<String, CompletableFuture<JSONObject>>()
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
        activeTargetPickerDismiss.getAndSet(null)?.invoke()
        activeInteractiveDismiss.getAndSet(null)?.invoke()
        plugin?.releaseManagedOffscreenWebView(forceDestroy = true)
      }
    }

    fun abortEngineTuneSessions() {
      activeTargetPickerDismiss.getAndSet(null)?.invoke()
      val plugin = activePlugin.get() ?: return
      plugin.abortAllSimpleSessionsInternal()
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

        val timeoutMs = args.timeoutMs.coerceIn(4_000L, 14_000L)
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
      val done = session.terminalQueued.get() && session.events.isEmpty()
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

  private fun collectCookiesForUrls(urls: List<String>): String {
    val cm = CookieManager.getInstance()
    runCatching { cm.flush() }
    val targets = LinkedHashSet<String>()
    urls.forEach { raw ->
      val clean = raw.trim()
      if (clean.isNotEmpty() && !clean.equals("about:blank", ignoreCase = true)) {
        targets.add(clean)
        runCatching {
          val uri = Uri.parse(clean)
          val scheme = uri.scheme
          val host = uri.host
          if (!scheme.isNullOrBlank() && !host.isNullOrBlank()) {
            targets.add("$scheme://$host/")
          }
        }
      }
    }
    val cookieMap = LinkedHashMap<String, String>()
    targets.forEach { u ->
      val raw = runCatching { cm.getCookie(u) }.getOrNull().orEmpty()
      raw.split(';').forEach { pair ->
        val clean = pair.trim()
        val eq = clean.indexOf('=')
        if (eq > 0) {
          cookieMap[clean.substring(0, eq).trim()] = clean
        }
      }
    }
    return cookieMap.values.joinToString("; ")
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
      var usedUa = args.userAgent.trim()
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
            finalUrl = wv.url?.takeIf { it.isNotBlank() && it != "about:blank" } ?: args.url
            if (completed) {
              mergedCookies = collectCookiesForUrls(listOf(args.url, finalUrl))
            }
            destroyWebViewSafely(wv)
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
            put("userAgent", usedUa)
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
            usedUa = userAgentString.orEmpty()
          }
        }
        webViewRef = wv
        installPortraitLockOnWebView(wv)

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        cm.setAcceptThirdPartyCookies(wv, true)
        args.cookies?.trim()?.takeIf { it.isNotEmpty() }?.let { rawCookie ->
          val existingNames = runCatching { cm.getCookie(args.url) }.getOrNull().orEmpty()
            .split(';')
            .mapNotNull { it.trim().substringBefore('=', "").trim().takeIf { n -> n.isNotEmpty() } }
            .toHashSet()
          rawCookie.split(';').forEach { part ->
            val clean = part.trim()
            val name = clean.substringBefore('=', "").trim()
            if (clean.isNotEmpty() && name.isNotEmpty() && !existingNames.contains(name)) {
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
        webViewRef?.let { destroyWebViewSafely(it) }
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
    wv.visibility = View.VISIBLE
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
      session.userAgent = userAgentString.orEmpty()
    }

    val cm = CookieManager.getInstance()
    cm.setAcceptCookie(true)
    cm.setAcceptThirdPartyCookies(wv, true)
    val cookieHeader = args.cookies?.trim()
    if (!cookieHeader.isNullOrEmpty()) {
      val existingNames = runCatching { cm.getCookie(args.url) }.getOrNull().orEmpty()
        .split(';')
        .mapNotNull { it.trim().substringBefore('=', "").trim().takeIf { n -> n.isNotEmpty() } }
        .toHashSet()
      cookieHeader.split(';').forEach { part ->
        val clean = part.trim()
        val name = clean.substringBefore('=', "").trim()
        if (clean.isNotEmpty() && name.isNotEmpty() && !existingNames.contains(name)) {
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
        val candidateUrl = url?.trim().orEmpty()
        if (!session.finished.get() && !session.extractionStarted && (candidateUrl.startsWith("http://") || candidateUrl.startsWith("https://"))) {
          val earlyTask = Runnable {
            if (session.finished.get() || session.extractionStarted) return@Runnable
            val live = view?.url?.trim().orEmpty().ifEmpty { candidateUrl }
            session.extractionStarted = true
            runExtractionDriver(session, view, live)
          }
          session.pendingDriverTask = earlyTask
          mainHandler.postDelayed(earlyTask, 2_200L)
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
        mainHandler.postDelayed(task, 180L)
      }

      override fun onReceivedError(
        view: WebView?,
        request: WebResourceRequest?,
        error: WebResourceError?,
      ) {
        super.onReceivedError(view, request, error)
        if (request?.isForMainFrame == true && !session.finished.get()) {
          val code = error?.errorCode ?: -1
          val desc = error?.description?.toString()?.take(160).orEmpty()
          teardownSession(session, "error", "net_error", "WebView load failed ($code): $desc")
        }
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

          if (mode !== 'canvas_stream') {
            let prevSig = '';
            let stableTicks = 0;
            for (let tick = 0; tick < 18; tick++) {
              if (window.__rtmagaCancel) break;
              const titleLow = String(document.title || '').toLowerCase();
              const bodyText = document.body ? String(document.body.innerText || '').trim() : '';
              const bodyLow = bodyText.slice(0, 600).toLowerCase();
              const isChallenge = titleLow.includes('just a moment') ||
                bodyLow.includes('verify you are human') ||
                bodyLow.includes('checking your browser') ||
                bodyLow.includes('cf-browser-verification');
              if (isChallenge && tick >= 2) break;
              const mainEl = document.querySelector('main, [role="main"]');
              const scopeEl = mainEl || document.body;
              const linkImgs = scopeEl ? scopeEl.querySelectorAll('a[href] img').length : 0;
              const imgs = scopeEl ? scopeEl.querySelectorAll('img').length : 0;
              const links = scopeEl ? scopeEl.querySelectorAll('a[href]').length : 0;
              const mainTextLen = mainEl ? String(mainEl.innerText || '').trim().length : 0;
              const pendingNet = Number(window.__rtmagaPendingNet || 0);
              const xhrHits = Number(window.__rtmagaXhrJsonCount || 0);
              const sig = linkImgs + ':' + imgs + ':' + links + ':' + xhrHits + ':' + Math.min(mainTextLen || bodyText.length, 4000);
              const hasCards = linkImgs >= 4 || (imgs >= 6 && links >= 8);
              const hasMainDirectory = pendingNet === 0 && Boolean(mainEl) && links >= 24 && mainTextLen >= 200 && tick >= 2;
              const hasXhrSettled = xhrHits >= 1 && tick >= 2 && (links >= 4 || imgs >= 2 || pendingNet === 0);
              const hasRichText = pendingNet === 0 && tick >= 5 && links >= 6 && (mainTextLen || bodyText.length) >= 350;
              if ((hasCards || hasMainDirectory || hasXhrSettled || hasRichText) && sig === prevSig) {
                stableTicks += 1;
                if (stableTicks >= 1) break;
              } else {
                stableTicks = 0;
              }
              prevSig = sig;
              await new Promise(r => setTimeout(r, 120));
            }
          }

          const capturedXhrCount = Number(window.__rtmagaXhrJsonCount || 0);
          const step = ${if (session.slowScroll) "Math.max(Math.floor((window.innerHeight || 960) * 0.5), 400)" else "Math.max(window.innerHeight || 960, 800)"};
          const scrollDelayMs = ${if (session.slowScroll) "80" else "30"};
          const maxScrollSteps = capturedXhrCount >= 1 ? 2 : 8;
          const settleDelayMs = capturedXhrCount >= 1 ? Math.min(${session.stabilityWaitMs}, 50) : ${session.stabilityWaitMs};
          let y = 0;
          for (let s = 0; s < maxScrollSteps; s++) {
            if (window.__rtmagaCancel) break;
            const h = Math.max(document.body ? document.body.scrollHeight : 0, 1920);
            window.scrollTo(0, y);
            window.dispatchEvent(new Event('scroll'));
            await new Promise(r => setTimeout(r, scrollDelayMs));
            if (y >= Math.min(h, 20000)) break;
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
            cookiesHeader = collectCookiesForUrls(listOf(finalUrl))
          }
          runCatching { wv.evaluateJavascript("window.__rtmagaCancel = true;", null) }
          runCatching { wv.removeJavascriptInterface(JS_BRIDGE_NAME) }
          if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            runCatching { WebViewCompat.removeWebMessageListener(wv, WEB_MESSAGE_SINK_NAME) }
          }
          destroyWebViewSafely(wv)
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
          put("userAgent", session.userAgent)
          put("partial", partial)
          put("pageCount", session.canvasStreamed.get())
          if (htmlPath != null) put("htmlPath", htmlPath)
          if (canvasSelectorDetected != null) put("canvasSelector", canvasSelectorDetected)
          if (errorCode != null) put("code", errorCode)
          if (errorDetail != null) put("detail", errorDetail)
        }
        session.events.offer(ev)
        session.terminalQueued.set(true)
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

  private fun shouldBlockLightweightSubresource(uri: Uri): Boolean {
    val scheme = uri.scheme?.lowercase() ?: return false
    if (scheme != "http" && scheme != "https") return false
    val path = uri.path?.lowercase() ?: return false
    return path.endsWith(".css") ||
      path.endsWith(".woff") ||
      path.endsWith(".woff2") ||
      path.endsWith(".ttf") ||
      path.endsWith(".otf") ||
      path.endsWith(".eot") ||
      path.endsWith(".png") ||
      path.endsWith(".jpg") ||
      path.endsWith(".jpeg") ||
      path.endsWith(".gif") ||
      path.endsWith(".webp") ||
      path.endsWith(".avif") ||
      path.endsWith(".svg") ||
      path.endsWith(".ico") ||
      path.endsWith(".mp4") ||
      path.endsWith(".webm") ||
      path.endsWith(".m3u8") ||
      path.endsWith(".mp3") ||
      path.endsWith(".wav") ||
      path.endsWith(".ogg") ||
      path.endsWith(".map")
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
        window.__rtmagaPendingNet = 0;
        window.__rtmagaXhrJsonCount = 0;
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
            window.__rtmagaXhrJsonCount = (window.__rtmagaXhrJsonCount || 0) + 1;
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
            window.__rtmagaPendingNet = (window.__rtmagaPendingNet || 0) + 1;
            return origFetch.apply(this, arguments).then((resp) => {
              try {
                const ct = (resp.headers && resp.headers.get('content-type')) || '';
                if (resp.ok && (ct.toLowerCase().includes('json') || ct === '')) {
                  resp.clone().text().then((t) => emit(resp.url || reqUrl, method, resp.status, reqHeaders, t)).catch(() => {});
                }
              } catch (_) {}
              return resp;
            }).finally(() => {
              window.__rtmagaPendingNet = Math.max(0, (window.__rtmagaPendingNet || 1) - 1);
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
          window.__rtmagaPendingNet = (window.__rtmagaPendingNet || 0) + 1;
          this.addEventListener('loadend', () => {
            window.__rtmagaPendingNet = Math.max(0, (window.__rtmagaPendingNet || 1) - 1);
          });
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
    val evalCallbacks: ConcurrentHashMap<String, CompletableFuture<String>> = ConcurrentHashMap(),
    val onAbort: AtomicReference<(() -> Unit)?> = AtomicReference(null),
    val permitReleased: AtomicBoolean = AtomicBoolean(false),
  )

  private fun releaseSimpleSessionPermit(session: SimpleSession) {
    if (session.permitReleased.compareAndSet(false, true)) {
      simpleWebPermit.release()
    }
  }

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
            if (!t || t.length < 16 || t.length > 1048576) return;
            const tr = t.trimStart();
            if (!tr.startsWith('{') && !tr.startsWith('[')) return;
            const abs = new URL(String(u || ''), window.location.href).href;
            const key = abs + ':' + tr.length;
            if (seen.has(key) || window.__rtmagaCapJson.length >= 48) return;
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

  private fun isInterstitialTitle(title: String): Boolean {
    val low = title.trim().lowercase()
    if (low.isEmpty()) return false
    return low.contains("just a moment") ||
      low.contains("attention required") ||
      low.contains("checking your browser") ||
      low.contains("verify you are human") ||
      low.contains("ddos-guard")
  }

  private fun buildChallengeTransitionCheckJs(): String {
    return """
      (function(){
        try {
          const html = (document.documentElement && document.documentElement.innerHTML || '').toLowerCase();
          const title = (document.title || '').toLowerCase();
          const active =
            title.includes('just a moment') ||
            title.includes('attention required') ||
            html.includes('_cf_chl_opt') ||
            html.includes('checking your browser before accessing') ||
            !!document.querySelector('#challenge-running,#challenge-stage,#challenge-form');
          return active ? '1' : '0';
        } catch (_) {
          return '0';
        }
      })();
    """.trimIndent()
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
      var dialogRef: Dialog? = null
      var webViewRef: WebView? = null
      var timeoutTask: Runnable? = null
      var usedUa = args.userAgent

      fun finishChallenge(verified: Boolean, cancelled: Boolean, timedOut: Boolean, webviewError: String? = null) {
        if (!finished.compareAndSet(false, true)) return
        timeoutTask?.let { mainHandler.removeCallbacks(it) }
        activeInteractiveDismiss.set(null)
        val wv = webViewRef
        webViewRef = null
        val finalUrl = runCatching { wv?.url }.getOrNull()?.takeIf { !it.isNullOrBlank() && it != "about:blank" } ?: args.url
        val cookiesHeader = if (!cancelled && !timedOut && webviewError == null) {
          collectCookiesForUrls(listOf(args.url, finalUrl))
        } else {
          ""
        }
        if (wv != null) {
          destroyWebViewSafely(wv)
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
          put("cookiesHeader", cookiesHeader)
          put("expiresInSecs", 86400)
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

        val doneBtn = Button(activity).apply {
          text = args.doneLabel.ifBlank { "Done" }
          isAllCaps = false
          setTextColor(Color.WHITE)
          setBackgroundColor(Color.parseColor("#2563EB"))
          setPadding(padH, padV / 2, padH, padV / 2)
          setOnClickListener { finishChallenge(true, false, false) }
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
            setSupportMultipleWindows(false)
            javaScriptCanOpenWindowsAutomatically = false
            if (args.userAgent.isNotBlank()) {
              userAgentString = args.userAgent
            }
            usedUa = userAgentString.orEmpty()
          }
        }
        webViewRef = wv
        installPortraitLockOnWebView(wv)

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
            if (url != null && url != "about:blank") {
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
          setCancelable(false)
          setCanceledOnTouchOutside(false)
          setOnKeyListener { _, keyCode, event ->
            if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
              val curWv = webViewRef
              if (curWv != null && curWv.canGoBack()) {
                curWv.goBack()
              } else {
                finishChallenge(true, false, false)
              }
              true
            } else {
              false
            }
          }
        }
        dialogRef = dialog
        activeInteractiveDismiss.set { finishChallenge(false, true, false) }

        val timeoutRunnable = Runnable {
          finishChallenge(false, false, true)
        }
        timeoutTask = timeoutRunnable
        mainHandler.postDelayed(timeoutRunnable, 300_000L)

        dialog.show()
        wv.loadUrl(args.url)
      } catch (t: Throwable) {
        finishChallenge(false, false, false, "WEBVIEW_UNAVAILABLE: ${t.message ?: t}")
      }
    }
  }

  private fun isPublicHttpsUri(uri: Uri): Boolean {
    val scheme = uri.scheme?.lowercase() ?: return false
    if (scheme != "https") return false
    return isPublicHttpUri(uri)
  }

  private fun isLoginPathUri(rawUrl: String): Boolean {
    val uri = runCatching { Uri.parse(rawUrl) }.getOrNull() ?: return false
    val segments = uri.pathSegments.orEmpty().map { it.lowercase() }
    if (segments.isEmpty()) return false
    val direct = setOf("login", "signin", "sign-in", "log-in", "dang-nhap", "dangnhap", "wp-login.php", "sign_in", "log_in")
    if (segments.any { it in direct }) return true
    for (i in 0 until segments.size - 1) {
      val a = segments[i]
      val b = segments[i + 1]
      if ((a in setOf("auth", "account", "accounts", "user", "users", "member", "sso") && b in setOf("login", "signin", "sign-in", "authorize")) ||
        (a in setOf("oauth", "oauth2") && b in setOf("authorize", "login"))
      ) {
        return true
      }
    }
    return false
  }

  private fun buildOriginUri(scheme: String, host: String): String =
    Uri.Builder().scheme(scheme).authority(host).path("/").build().toString()

  private fun isDisallowedUserAgentUrl(rawUrl: String): Boolean {
    val low = rawUrl.lowercase()
    return low.contains("disallowed_useragent") ||
      (low.contains("oauth") && low.contains("error") && low.contains("useragent"))
  }

  private fun isIpLiteralHost(host: String): Boolean {
    if (host.contains(':')) return true
    val parts = host.split('.')
    return parts.size == 4 && parts.all { seg -> seg.isNotEmpty() && seg.all { it.isDigit() } }
  }

  private fun normalizeOriginHost(raw: String?): String {
    val clean = raw
      ?.trim()
      ?.removePrefix("[")
      ?.removeSuffix("]")
      ?.trimEnd('.')
      ?.lowercase()
      ?: return ""
    return clean.removePrefix("www.")
  }

  private fun isSameOriginDomain(candidateHost: String?, originHost: String): Boolean {
    val cand = normalizeOriginHost(candidateHost)
    val orig = normalizeOriginHost(originHost)
    if (cand.isEmpty() || orig.isEmpty()) return false
    if (cand == orig) return true
    if (isIpLiteralHost(cand) || isIpLiteralHost(orig)) return false
    if (cand.endsWith(".$orig") || orig.endsWith(".$cand")) return true
    val regCand = registrableRoot(cand)
    val regOrig = registrableRoot(orig)
    return regCand.isNotEmpty() && regCand == regOrig
  }

  private fun deriveParentDomain(host: String): String? {
    val clean = host.trim().removePrefix("[").removeSuffix("]").trimEnd('.').lowercase()
    if (clean.isEmpty() || isIpLiteralHost(clean)) return null
    val parts = clean.split('.').filter { it.isNotEmpty() }
    if (parts.size < 3) return null
    val second = parts[parts.size - 2]
    val tld = parts[parts.size - 1]
    val isMultiPart = tld.length == 2 && second.length <= 3
    if (isMultiPart) {
      return if (parts.size >= 4) parts.takeLast(3).joinToString(".") else null
    }
    return "$second.$tld"
  }

  private fun registrableRoot(host: String): String {
    val clean = host.trim().removePrefix("[").removeSuffix("]").trimEnd('.').lowercase()
    if (clean.isEmpty() || isIpLiteralHost(clean)) return clean
    return deriveParentDomain(clean) ?: clean
  }

  private fun collectScopedCookiesForHosts(
    initialHost: String,
    finalHost: String,
    hosts: Collection<String>,
  ): JSONArray {
    val cm = CookieManager.getInstance()
    runCatching { cm.flush() }
    val allowedRoots = LinkedHashSet<String>()
    if (initialHost.isNotBlank()) allowedRoots.add(registrableRoot(initialHost))
    if (finalHost.isNotBlank()) allowedRoots.add(registrableRoot(finalHost))
    val ordered = LinkedHashSet<String>()
    hosts.forEach { raw ->
      val clean = raw.trim().trimEnd('.').lowercase()
      if (clean.isNotEmpty() && registrableRoot(clean) in allowedRoots) {
        deriveParentDomain(clean)?.let { ordered.add(it) }
        ordered.add(clean)
      }
    }
    val parentSubNames = HashMap<String, MutableSet<String>>()
    val out = JSONArray()
    ordered.sortedBy { it.length }.forEach { host ->
      val hostRaw = runCatching { cm.getCookie(buildOriginUri("https", host)) }.getOrNull().orEmpty()
      if (hostRaw.isBlank()) return@forEach
      val probeHost = "rtmaga-sub-probe.$host"
      val subRaw = runCatching { cm.getCookie(buildOriginUri("https", probeHost)) }.getOrNull().orEmpty()
      val subNames = HashSet<String>()
      subRaw.split(';').forEach { pair ->
        val eq = pair.indexOf('=')
        if (eq > 0) subNames.add(pair.substring(0, eq).trim())
      }
      val inheritedFromParent = deriveParentDomain(host)?.let { parentSubNames[it] }.orEmpty()
      hostRaw.split(';').forEach { segment ->
        val clean = segment.trim()
        val eq = clean.indexOf('=')
        if (eq <= 0) return@forEach
        val name = clean.substring(0, eq).trim()
        val value = clean.substring(eq + 1).trim()
        if (name.isEmpty() || value.contains('\r') || value.contains('\n')) return@forEach
        if (name in inheritedFromParent) return@forEach
        val includeSub = name in subNames
        if (includeSub) {
          parentSubNames.getOrPut(host) { HashSet() }.add(name)
        }
        out.put(JSONObject().apply {
          put("host", host)
          put("name", name)
          put("value", value)
          put("includeSubdomains", includeSub)
        })
      }
    }
    return out
  }

  private fun buildStorageTokenReadJs(): String =
    "(function(){try{var bad=/pass|pwd|pin|cvv|card|secret_question/i;var keyRx=/(?:^|[_\\.\\-\\/])(token|jwt|auth|access[_-]?token|id[_-]?token|session[_-]?token|bearer|api[_-]?token)(?:$|[_\\.\\-\\/])/i;var jwtRx=/^[A-Za-z0-9_-]{10,}\\.[A-Za-z0-9_-]{10,}\\.[A-Za-z0-9_-]{10,}$/;var clean=function(v){if(typeof v!=='string')return '';var s=v.trim().replace(/^[\"']|[\"']$/g,'').replace(/^Bearer\\s+/i,'').trim();if(s.length<16||s.length>4096||/[\\s\"'\\\\;]/.test(s))return '';return s;};var inspectObj=function(obj,d){if(!obj||typeof obj!=='object'||d>3)return '';var ks=Object.keys(obj);for(var i=0;i<ks.length;i++){var k=ks[i];if(bad.test(k))continue;var val=obj[k];if(typeof val==='string'){var c=clean(val);if(c&&(keyRx.test(k)||jwtRx.test(c)))return c;}else if(val&&typeof val==='object'){var n=inspectObj(val,d+1);if(n)return n;}}return '';};var stores=[window.localStorage,window.sessionStorage];for(var si=0;si<stores.length;si++){var st=stores[si];if(!st)continue;for(var i=0;i<st.length;i++){var k=st.key(i);if(!k||bad.test(k))continue;var raw=st.getItem(k);if(!raw)continue;if(raw.charAt(0)==='{'){try{var f=inspectObj(JSON.parse(raw),0);if(f)return f;}catch(_){}}else{var c=clean(raw);if(c&&(keyRx.test(k)||jwtRx.test(c)))return c;}}}return '';}catch(_){return '';}})()"

  @SuppressLint("SetJavaScriptEnabled")
  @Command
  fun openLoginSession(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(LoginSessionArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (args.url.isBlank() || parsedUri == null || !isPublicHttpsUri(parsedUri)) {
      invoke.reject("login requires a public HTTPS URL")
      return
    }
    val initialHost = parsedUri.host?.lowercase().orEmpty()
    val newFuture = CompletableFuture<JSONObject>()
    val existing = activeLoginByHost.putIfAbsent(initialHost, newFuture)
    if (existing != null) {
      ioExecutor.execute {
        try {
          val res = existing.get(610, TimeUnit.SECONDS)
          invoke.resolve(jsonToJsObject(res))
        } catch (ex: Throwable) {
          invoke.reject(ex.message ?: "login wait failed")
        }
      }
      return
    }

    mainHandler.post {
      if (activity.isFinishing || activity.isDestroyed) {
        val err = JSONObject().apply {
          put("status", "webview_error")
          put("host", initialHost)
          put("finalUrl", args.url)
          put("errorDetail", "activity_unavailable")
        }
        activeLoginByHost.remove(initialHost, newFuture)
        newFuture.complete(err)
        invoke.resolve(jsonToJsObject(err))
        return@post
      }

      val finished = AtomicBoolean(false)
      val visitedHosts = java.util.Collections.synchronizedSet(LinkedHashSet<String>())
      visitedHosts.add(initialHost)
      var dialogRef: Dialog? = null
      var webViewRef: WebView? = null
      var timeoutTask: Runnable? = null
      var usedUa = ""
      var googleBlocked = false
      var oauth403Seen = false
      var lastNetworkError: String? = null

      fun teardownAndResolve(
        status: String,
        finalUrl: String,
        cookies: JSONArray,
        authToken: String?,
        errorDetail: String? = null,
      ) {
        if (!finished.compareAndSet(false, true)) return
        timeoutTask?.let { mainHandler.removeCallbacks(it) }
        activeInteractiveDismiss.set(null)
        val wv = webViewRef
        webViewRef = null
        if (wv != null) {
          destroyWebViewSafely(wv)
        }
        runCatching { dialogRef?.dismiss() }
        dialogRef = null
        val payload = JSONObject().apply {
          put("status", status)
          put("host", initialHost)
          put("finalUrl", finalUrl)
          put("userAgent", usedUa)
          put("cookies", cookies)
          if (!authToken.isNullOrBlank()) put("authToken", authToken)
          put("stillOnLoginPage", isLoginPathUri(finalUrl))
          if (!errorDetail.isNullOrBlank()) put("errorDetail", errorDetail)
        }
        activeLoginByHost.remove(initialHost, newFuture)
        newFuture.complete(payload)
        invoke.resolve(jsonToJsObject(payload))
      }

      fun finishImmediate(status: String, errorDetail: String? = null) {
        val finalUrl = runCatching { webViewRef?.url }.getOrNull()
          ?.takeIf { !it.isNullOrBlank() && it != "about:blank" }
          ?: args.url
        teardownAndResolve(status, finalUrl, JSONArray(), null, errorDetail)
      }

      fun completeFromDoneButton() {
        if (finished.get()) return
        val wv = webViewRef
        val finalUrl = runCatching { wv?.url }.getOrNull()
          ?.takeIf { !it.isNullOrBlank() && it != "about:blank" }
          ?: args.url
        if (googleBlocked || isDisallowedUserAgentUrl(finalUrl)) {
          teardownAndResolve("google_blocked", finalUrl, JSONArray(), null, "disallowed_useragent")
          return
        }
        val netErr = lastNetworkError
        if (netErr != null) {
          teardownAndResolve("network_error", finalUrl, JSONArray(), null, netErr)
          return
        }
        val finalHost = runCatching { Uri.parse(finalUrl).host?.lowercase() }.getOrNull().orEmpty()
        if (finalHost.isNotBlank()) {
          visitedHosts.add(finalHost)
        }
        val scopedCookies = collectScopedCookiesForHosts(initialHost, finalHost, visitedHosts)
        if (wv == null) {
          teardownAndResolve("completed", finalUrl, scopedCookies, null)
          return
        }
        val tokenResolved = AtomicBoolean(false)
        val fallbackRunnable = Runnable {
          if (tokenResolved.compareAndSet(false, true)) {
            teardownAndResolve("completed", finalUrl, scopedCookies, null)
          }
        }
        mainHandler.postDelayed(fallbackRunnable, 1500L)
        runCatching {
          wv.evaluateJavascript(buildStorageTokenReadJs()) { raw ->
            mainHandler.removeCallbacks(fallbackRunnable)
            if (!tokenResolved.compareAndSet(false, true)) return@evaluateJavascript
            val decoded = runCatching {
              if (raw.isNullOrBlank() || raw == "null") null else JSONArray("[$raw]").optString(0, "").ifBlank { null }
            }.getOrNull()
            teardownAndResolve("completed", finalUrl, scopedCookies, decoded)
          }
        }.onFailure {
          mainHandler.removeCallbacks(fallbackRunnable)
          if (tokenResolved.compareAndSet(false, true)) {
            teardownAndResolve("completed", finalUrl, scopedCookies, null)
          }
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
          text = initialHost
          setTextColor(Color.WHITE)
          textSize = 14f
          maxLines = 1
          ellipsize = TextUtils.TruncateAt.END
          layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }

        val closeBtn = Button(activity).apply {
          text = args.closeLabel.ifBlank { "Close" }
          isAllCaps = false
          setTextColor(Color.parseColor("#D1D5DB"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener {
            if (googleBlocked) {
              finishImmediate("google_blocked", "disallowed_useragent")
            } else {
              finishImmediate("cancelled")
            }
          }
        }

        val doneBtn = Button(activity).apply {
          text = args.doneLabel.ifBlank { "Done" }
          isAllCaps = false
          setTextColor(Color.WHITE)
          setBackgroundColor(Color.parseColor("#2563EB"))
          setPadding(padH, padV / 2, padH, padV / 2)
          setOnClickListener { completeFromDoneButton() }
        }

        topBar.addView(titleView)
        topBar.addView(closeBtn)
        topBar.addView(doneBtn)

        val noticeBanner = TextView(activity).apply {
          visibility = View.GONE
          setBackgroundColor(Color.parseColor("#7C2D12"))
          setTextColor(Color.parseColor("#FFEDD5"))
          textSize = 12.5f
          setPadding(padH, padV, padH, padV)
          layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
          )
        }

        fun showNotice(message: String) {
          noticeBanner.text = message
          noticeBanner.visibility = View.VISIBLE
        }

        fun hideNotice() {
          noticeBanner.visibility = View.GONE
        }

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
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            useWideViewPort = true
            loadWithOverviewMode = true
            setSupportMultipleWindows(false)
            javaScriptCanOpenWindowsAutomatically = false
            usedUa = userAgentString.orEmpty()
          }
        }
        webViewRef = wv
        installPortraitLockOnWebView(wv)

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        cm.setAcceptThirdPartyCookies(wv, true)

        wv.webViewClient = object : WebViewClient() {
          override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
            val target = request?.url ?: return true
            if (!isPublicHttpsUri(target)) {
              showNotice(args.httpsOnlyNotice.ifBlank { "Only HTTPS links are allowed for login." })
              return true
            }
            target.host?.lowercase()?.takeIf { it.isNotBlank() }?.let { visitedHosts.add(it) }
            return false
          }

          override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
            super.onPageStarted(view, url, favicon)
            if (url != null && url != "about:blank") {
              val curHost = runCatching { Uri.parse(url).host?.lowercase() }.getOrNull().orEmpty()
              if (curHost.isNotEmpty()) {
                titleView.text = curHost
                visitedHosts.add(curHost)
              }
              oauth403Seen = false
              if (isDisallowedUserAgentUrl(url)) {
                googleBlocked = true
                showNotice(args.googleBlockedNotice)
              } else if (registrableRoot(curHost) == registrableRoot(initialHost)) {
                googleBlocked = false
                lastNetworkError = null
                hideNotice()
              }
            }
          }

          override fun doUpdateVisitedHistory(view: WebView?, url: String?, isReload: Boolean) {
            super.doUpdateVisitedHistory(view, url, isReload)
            if (url != null && url != "about:blank") {
              val curHost = runCatching { Uri.parse(url).host?.lowercase() }.getOrNull().orEmpty()
              if (curHost.isNotEmpty()) {
                titleView.text = curHost
                visitedHosts.add(curHost)
              }
            }
          }

          override fun onPageFinished(view: WebView?, url: String?) {
            super.onPageFinished(view, url)
            if (url != null && url != "about:blank") {
              val curHost = runCatching { Uri.parse(url).host?.lowercase() }.getOrNull().orEmpty()
              if (curHost.isNotEmpty()) {
                titleView.text = curHost
                visitedHosts.add(curHost)
              }
              val lowUrl = url.lowercase()
              if (isDisallowedUserAgentUrl(url)) {
                googleBlocked = true
                showNotice(args.googleBlockedNotice)
              } else if (oauth403Seen || (lowUrl.contains("oauth") && lowUrl.contains("error"))) {
                view?.evaluateJavascript(
                  "(function(){try{var t=(document.body&&document.body.innerText)||'';return /disallowed_useragent|403[^\\n]{0,40}disallowed/i.test(t)?'1':'0';}catch(_){return '0';}})()"
                ) { res ->
                  if (res?.contains("1") == true) {
                    googleBlocked = true
                    showNotice(args.googleBlockedNotice)
                  }
                }
              }
            }
          }

          override fun onReceivedHttpError(
            view: WebView?,
            request: WebResourceRequest?,
            errorResponse: WebResourceResponse?,
          ) {
            super.onReceivedHttpError(view, request, errorResponse)
            if (request?.isForMainFrame == true) {
              val reqUrl = request.url?.toString().orEmpty().lowercase()
              val code = errorResponse?.statusCode ?: 0
              if (code == 403 && (reqUrl.contains("oauth") || reqUrl.contains("disallowed_useragent"))) {
                oauth403Seen = true
                if (reqUrl.contains("disallowed_useragent")) {
                  googleBlocked = true
                  showNotice(args.googleBlockedNotice)
                }
              }
            }
          }

          override fun onReceivedError(
            view: WebView?,
            request: WebResourceRequest?,
            error: WebResourceError?,
          ) {
            super.onReceivedError(view, request, error)
            if (request?.isForMainFrame == true) {
              val code = error?.errorCode ?: -1
              if (code == ERROR_HOST_LOOKUP || code == ERROR_CONNECT || code == ERROR_TIMEOUT || code == ERROR_IO || code == ERROR_UNKNOWN) {
                lastNetworkError = error?.description?.toString()?.takeIf { it.isNotBlank() } ?: "network_error"
                showNotice(args.offlineNotice)
              }
            }
          }

          override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
            finishImmediate("webview_error", "render_process_gone")
            return true
          }
        }

        root.addView(topBar)
        root.addView(noticeBanner)
        root.addView(wv)

        val handleBackAction = {
          val curWv = webViewRef
          if (curWv != null && curWv.canGoBack()) {
            curWv.goBack()
          } else if (googleBlocked) {
            finishImmediate("google_blocked", "disallowed_useragent")
          } else {
            finishImmediate("cancelled")
          }
        }

        val dialog = object : Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen) {
          @Suppress("DEPRECATION")
          override fun onBackPressed() {
            handleBackAction()
          }
        }.apply {
          setContentView(root)
          setCancelable(false)
          setCanceledOnTouchOutside(false)
          setOnKeyListener { _, keyCode, event ->
            if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
              handleBackAction()
              true
            } else {
              false
            }
          }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
          val backCb = OnBackInvokedCallback { handleBackAction() }
          runCatching {
            dialog.onBackInvokedDispatcher.registerOnBackInvokedCallback(
              OnBackInvokedDispatcher.PRIORITY_DEFAULT,
              backCb,
            )
          }
        }
        dialogRef = dialog
        activeInteractiveDismiss.set { finishImmediate("cancelled") }

        val timeoutRunnable = Runnable {
          finishImmediate("timed_out")
        }
        timeoutTask = timeoutRunnable
        mainHandler.postDelayed(timeoutRunnable, 600_000L)

        dialog.show()
        wv.loadUrl(args.url)
      } catch (t: Throwable) {
        finishImmediate("webview_error", "WEBVIEW_UNAVAILABLE: ${t.message ?: t}")
      }
    }
  }

  @Command
  fun clearWebLoginData(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(ClearWebLoginArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    mainHandler.post {
      try {
        val cm = CookieManager.getInstance()
        val ws = WebStorage.getInstance()
        if (args.clearAll || args.domain.isBlank()) {
          cm.removeAllCookies {
            runCatching { cm.flush() }
          }
          runCatching { ws.deleteAllData() }
        } else {
          val clean = args.domain.trim().trimStart('.').trimEnd('.').lowercase()
          val wwwHost = "www.$clean"
          val origins = listOf(
            buildOriginUri("https", clean),
            buildOriginUri("https", wwwHost),
            buildOriginUri("http", clean),
          )
          val names = LinkedHashSet<String>()
          origins.forEach { origin ->
            val raw = runCatching { cm.getCookie(origin) }.getOrNull().orEmpty()
            raw.split(';').forEach { part ->
              val eq = part.indexOf('=')
              if (eq > 0) {
                val n = part.substring(0, eq).trim()
                if (n.isNotEmpty()) names.add(n)
              }
            }
          }
          names.forEach { name ->
            origins.forEach { origin ->
              cm.setCookie(origin, "$name=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/")
              cm.setCookie(origin, "$name=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Domain=$clean; Path=/")
              cm.setCookie(origin, "$name=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Domain=.$clean; Path=/")
            }
          }
          runCatching { cm.flush() }
          origins.forEach { origin ->
            runCatching { ws.deleteOrigin(origin) }
          }
        }
        invoke.resolve(JSObject().apply { put("ok", true) })
      } catch (t: Throwable) {
        invoke.reject(t.message ?: "clearWebLoginData failed")
      }
    }
  }

  @Command
  fun updateReaderWebViewOverlay(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(UpdateReaderWebViewOverlayArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    mainHandler.post {
      val current = activeReaderTranslate.get()
      if (current != null && current.sessionId == args.sessionId) {
        current.applyOverlay(args.seq, args.renderJson, args.statusText, args.errorText)
      }
    }
    invoke.resolve(JSObject().apply { put("ok", true) })
  }

  @Command
  fun resumeReaderWebView(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(ResumeReaderWebViewArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    mainHandler.post {
      val current = activeReaderTranslate.get()
      if (current != null && current.sessionId == args.sessionId) {
        current.resumeFromSettings(args.retranslateNow)
      }
    }
    invoke.resolve(JSObject().apply { put("ok", true) })
  }

  @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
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
      val readerSessionId = "wvtr-${readerTranslateSessionSeq.incrementAndGet()}-${System.currentTimeMillis()}"
      val translateSeq = AtomicInteger(0)
      var dialogRef: Dialog? = null
      var webViewRef: WebView? = null
      var overlayRef: WebViewTranslateOverlayView? = null
      var pendingNavEmit: Runnable? = null
      var pendingScrollEmit: Runnable? = null
      var pendingCaptureTask: Runnable? = null
      var lastUrl = args.url
      var lastTitle = args.displayTitle.trim().ifBlank { "Reader" }
      var originHost = normalizeOriginHost(parsedUri.host)
      var initialLoadCompleted = false
      var initialServerRedirectHost: String? = null
      var isBookmarked = args.bookmarked
      var lastScrollRatio = 0.0
      var reportedBottomForUrl = ""
      var translateEnabled = false
      var isPointerDown = false
      var needsRecapture = false
      var inFlightTranslate = false
      var isCapturing = false
      var hasTranslateError = false
      var lastMoveRescheduleMs = 0L
      var touchDownX = 0f
      var touchDownY = 0f
      var lastSnapFile: File? = null
      val defaultModeBadge = "WebView, no offline"
      val aiSnapDir = File(activity.cacheDir, "ai_ocr_tmp")

      fun emitNavEvent(url: String, title: String, scrollRatio: Double) {
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("mangaId", args.mangaId)
          put("url", url)
          put("title", title)
          put("scrollRatio", scrollRatio.coerceIn(0.0, 1.0))
          put("timestampMs", System.currentTimeMillis())
          initialServerRedirectHost?.let { put("migratedOriginHost", it) }
        }
        main.dispatchWebEvent("rtmaga:webview-reader-nav", detail.toString())
      }

      fun dispatchScrollRatioNow(url: String, ratio: Double) {
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("mangaId", args.mangaId)
          put("url", url)
          put("scrollRatio", ratio.coerceIn(0.0, 1.0))
        }
        main.dispatchWebEvent("rtmaga:webview-reader-scroll", detail.toString())
      }

      fun emitScrollRatioEvent(url: String, ratio: Double) {
        lastScrollRatio = ratio.coerceIn(0.0, 1.0)
        if (lastScrollRatio >= 0.95 && reportedBottomForUrl != url) {
          reportedBottomForUrl = url
          pendingScrollEmit?.let { mainHandler.removeCallbacks(it) }
          pendingScrollEmit = null
          dispatchScrollRatioNow(url, lastScrollRatio)
          return
        }
        pendingScrollEmit?.let { mainHandler.removeCallbacks(it) }
        val task = Runnable {
          pendingScrollEmit = null
          if (!closed.get()) {
            dispatchScrollRatioNow(lastUrl, lastScrollRatio)
          }
        }
        pendingScrollEmit = task
        mainHandler.postDelayed(task, 1200L)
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

      fun emitOpenTranslateSettings() {
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("sessionId", readerSessionId)
          put("mangaId", args.mangaId)
          put("chapterUrl", lastUrl)
          put("mangaTitle", lastTitle)
        }
        main.dispatchWebEvent("rtmaga:webview-reader-open-settings", detail.toString())
      }

      fun emitTranslateCancel(seq: Int) {
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("sessionId", readerSessionId)
          put("seq", seq)
        }
        main.dispatchWebEvent("rtmaga:webview-reader-translate-cancel", detail.toString())
      }

      fun emitTranslateCapture(seq: Int, imagePath: String) {
        val main = activity as? MainActivity ?: return
        val detail = JSONObject().apply {
          put("sessionId", readerSessionId)
          put("seq", seq)
          put("mangaId", args.mangaId)
          put("chapterUrl", lastUrl)
          put("imagePath", imagePath)
        }
        main.dispatchWebEvent("rtmaga:webview-reader-translate-capture", detail.toString())
      }

      fun finishReader(action: String, errorMsg: String? = null) {
        if (!closed.compareAndSet(false, true)) return
        pendingNavEmit?.let { mainHandler.removeCallbacks(it) }
        pendingScrollEmit?.let { mainHandler.removeCallbacks(it) }
        pendingScrollEmit = null
        pendingCaptureTask?.let { mainHandler.removeCallbacks(it) }
        pendingCaptureTask = null
        translateEnabled = false
        val finalSeq = translateSeq.incrementAndGet()
        val curTranslate = activeReaderTranslate.get()
        if (curTranslate != null && curTranslate.sessionId == readerSessionId) {
          activeReaderTranslate.compareAndSet(curTranslate, null)
        }
        if (inFlightTranslate) {
          inFlightTranslate = false
          emitTranslateCancel(finalSeq)
        }
        overlayRef?.clear()
        overlayRef = null
        val staleSnap = lastSnapFile
        lastSnapFile = null
        if (staleSnap != null) {
          ioExecutor.execute { runCatching { staleSnap.delete() } }
        }
        activeInteractiveDismiss.set(null)
        val wv = webViewRef
        webViewRef = null
        if (wv != null) {
          runCatching {
            val cur = wv.url
            val curUri = cur?.let { runCatching { Uri.parse(it) }.getOrNull() }
            if (!cur.isNullOrBlank() &&
              cur != "about:blank" &&
              curUri != null &&
              isPublicHttpUri(curUri) &&
              isSameOriginDomain(curUri.host, originHost)
            ) {
              lastUrl = cur
              val t = wv.title
              if (!t.isNullOrBlank() && !isInterstitialTitle(t)) {
                lastTitle = t
              }
            }
          }
          runCatching { wv.removeJavascriptInterface(READER_TRANSLATE_JS_BRIDGE) }
          runCatching { CookieManager.getInstance().flush() }
          destroyWebViewSafely(wv)
        }
        runCatching { dialogRef?.dismiss() }
        dialogRef = null
        val res = JSObject().apply {
          put("action", action)
          put("finalUrl", lastUrl)
          put("finalTitle", lastTitle)
          put("bookmarked", isBookmarked)
          put("scrollRatio", lastScrollRatio)
          initialServerRedirectHost?.let { put("migratedOriginHost", it) }
          if (errorMsg != null) put("error", errorMsg)
        }
        invoke.resolve(res)
      }

      try {
        val density = activity.resources.displayMetrics.density.coerceAtLeast(1f)
        val padH = (8 * density).toInt()
        val padV = (6 * density).toInt()
        val btnPadH = (8 * density).toInt()
        val scrollTouchSlopPx = 10f * density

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
          minWidth = 0
          minimumWidth = 0
          setPadding(btnPadH, 0, btnPadH, 0)
          setTextColor(Color.parseColor("#E5E7EB"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener { finishReader("closed") }
        }

        val titleCol = LinearLayout(activity).apply {
          orientation = LinearLayout.VERTICAL
          setPadding((4 * density).toInt(), 0, (4 * density).toInt(), 0)
          layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }

        val titleView = TextView(activity).apply {
          text = lastTitle
          setTextColor(Color.WHITE)
          textSize = 13f
          maxLines = 1
          ellipsize = TextUtils.TruncateAt.END
        }

        val badgeIdleColor = Color.parseColor("#9CA3AF")
        val badgeActiveColor = Color.parseColor("#93C5FD")
        val badgeDoneColor = Color.parseColor("#86EFAC")
        val badgeErrorColor = Color.parseColor("#FCA5A5")
        var lastBadgeText = defaultModeBadge
        var lastBadgeColor = badgeIdleColor

        val modeBadgeView = TextView(activity).apply {
          text = defaultModeBadge
          setTextColor(badgeIdleColor)
          textSize = 10f
          maxLines = 1
          ellipsize = TextUtils.TruncateAt.END
        }
        fun setBadge(text: String, color: Int) {
          if (lastBadgeColor != color) {
            lastBadgeColor = color
            modeBadgeView.setTextColor(color)
          }
          if (lastBadgeText != text) {
            lastBadgeText = text
            modeBadgeView.text = text
          }
        }
        titleCol.addView(titleView)
        titleCol.addView(modeBadgeView)

        val overlayView = WebViewTranslateOverlayView(activity).apply {
          layoutParams = FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT,
          )
        }
        overlayRef = overlayView

        fun styleTranslateBtn(btn: Button, active: Boolean) {
          val bg = GradientDrawable().apply {
            cornerRadius = 14f * density
            setColor(if (active) Color.parseColor("#2563EB") else Color.parseColor("#262B38"))
          }
          btn.background = bg
          btn.setTextColor(if (active) Color.WHITE else Color.parseColor("#D1D5DB"))
        }

        fun syncJsTranslateFlag(active: Boolean) {
          webViewRef?.evaluateJavascript("window.__rtmagaWvTranslateActive=$active;", null)
        }

        var scheduleCaptureFn: ((Long) -> Unit)? = null

        fun cancelAndClearTranslate(reschedule: Boolean, delayMs: Long = READER_TRANSLATE_SETTLE_MS) {
          pendingCaptureTask?.let { mainHandler.removeCallbacks(it) }
          pendingCaptureTask = null
          val seq = translateSeq.incrementAndGet()
          overlayView.clear()
          hasTranslateError = false
          if (inFlightTranslate) {
            inFlightTranslate = false
            emitTranslateCancel(seq)
          }
          if (translateEnabled) {
            setBadge(args.translateOnLabel.ifBlank { "AI Translate" }, badgeActiveColor)
            if (reschedule && !isPointerDown) {
              scheduleCaptureFn?.invoke(delayMs)
            }
          }
        }

        fun onViewportMoved() {
          if (closed.get() || !translateEnabled) return
          needsRecapture = true
          val mustClearImmediately = overlayView.hasContent() || inFlightTranslate || hasTranslateError
          if (mustClearImmediately) {
            lastMoveRescheduleMs = System.currentTimeMillis()
            cancelAndClearTranslate(reschedule = !isPointerDown, delayMs = READER_TRANSLATE_SETTLE_MS)
            return
          }
          if (isPointerDown) {
            if (pendingCaptureTask != null) {
              pendingCaptureTask?.let { mainHandler.removeCallbacks(it) }
              pendingCaptureTask = null
            }
            return
          }
          val now = System.currentTimeMillis()
          if (now - lastMoveRescheduleMs >= 120L || pendingCaptureTask == null) {
            lastMoveRescheduleMs = now
            scheduleCaptureFn?.invoke(READER_TRANSLATE_SETTLE_MS)
          }
        }

        fun openTranslateSettings() {
          if (closed.get()) return
          pendingCaptureTask?.let { mainHandler.removeCallbacks(it) }
          pendingCaptureTask = null
          if (inFlightTranslate) {
            inFlightTranslate = false
            emitTranslateCancel(translateSeq.incrementAndGet())
          }
          runCatching { dialogRef?.hide() }
          emitOpenTranslateSettings()
        }

        titleCol.setOnClickListener {
          if (!translateEnabled) return@setOnClickListener
          if (hasTranslateError) {
            openTranslateSettings()
          } else {
            scheduleCaptureFn?.invoke(80L)
          }
        }

        fun captureViewportForTranslate() {
          if (closed.get() || !translateEnabled || isPointerDown || isCapturing) return
          val wv = webViewRef ?: return
          val dialog = dialogRef ?: return
          if (!dialog.isShowing || !wv.isAttachedToWindow || wv.width < 32 || wv.height < 32) {
            return
          }
          val seq = translateSeq.incrementAndGet()
          needsRecapture = false
          hasTranslateError = false
          isCapturing = true
          inFlightTranslate = true
          setBadge(args.translatingLabel.ifBlank { "Translating..." }, badgeActiveColor)
          val hadBubbles = overlayView.hasContent()
          overlayView.clear()
          overlayView.visibility = View.INVISIBLE

          fun finishWithBitmap(captured: Bitmap, ok: Boolean) {
            overlayView.visibility = View.VISIBLE
            isCapturing = false
            if (!ok || closed.get() || !translateEnabled || seq != translateSeq.get()) {
              runCatching { captured.recycle() }
              if (seq == translateSeq.get()) {
                inFlightTranslate = false
              }
              return
            }
            ioExecutor.execute {
              try {
                aiSnapDir.mkdirs()
                lastSnapFile?.let { prev -> runCatching { prev.delete() } }
                val outFile = File(aiSnapDir, "wv_snap_${readerSessionId}_${seq}.jpg")
                FileOutputStream(outFile).use { fos ->
                  captured.compress(Bitmap.CompressFormat.JPEG, 92, fos)
                }
                lastSnapFile = outFile
                mainHandler.post {
                  if (closed.get() || !translateEnabled || seq != translateSeq.get()) {
                    ioExecutor.execute { runCatching { outFile.delete() } }
                    if (seq == translateSeq.get()) {
                      inFlightTranslate = false
                    }
                  } else {
                    emitTranslateCapture(seq, outFile.absolutePath)
                  }
                }
              } catch (_: Throwable) {
                mainHandler.post {
                  if (!closed.get() && seq == translateSeq.get()) {
                    inFlightTranslate = false
                    hasTranslateError = true
                    setBadge("Capture failed", badgeErrorColor)
                  }
                }
              } finally {
                runCatching { captured.recycle() }
              }
            }
          }

          fun drawFallback(target: Bitmap): Boolean {
            return runCatching {
              val canvas = Canvas(target)
              val sx = target.width.toFloat() / wv.width.toFloat()
              val sy = target.height.toFloat() / wv.height.toFloat()
              canvas.scale(sx, sy)
              canvas.translate(-wv.scrollX.toFloat(), -wv.scrollY.toFloat())
              wv.draw(canvas)
              true
            }.getOrDefault(false)
          }

          fun runCaptureNow() {
            if (closed.get() || !translateEnabled || isPointerDown || seq != translateSeq.get()) {
              overlayView.visibility = View.VISIBLE
              isCapturing = false
              if (seq == translateSeq.get()) {
                inFlightTranslate = false
              }
              return
            }
            val srcW = wv.width
            val srcH = wv.height
            if (srcW < 32 || srcH < 32) {
              overlayView.visibility = View.VISIBLE
              isCapturing = false
              inFlightTranslate = false
              return
            }
            val dstW = min(srcW, READER_TRANSLATE_MAX_CAPTURE_WIDTH)
            val dstH = ((srcH.toLong() * dstW.toLong()) / srcW.toLong()).toInt().coerceAtLeast(1)
            val bmp = try {
              Bitmap.createBitmap(dstW, dstH, Bitmap.Config.ARGB_8888)
            } catch (_: Throwable) {
              overlayView.visibility = View.VISIBLE
              isCapturing = false
              inFlightTranslate = false
              return
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
              val win = dialog.window
              val decor = win?.decorView
              val loc = IntArray(2)
              wv.getLocationInWindow(loc)
              val left = loc[0].coerceAtLeast(0)
              val top = loc[1].coerceAtLeast(0)
              val right = if (decor != null) min(loc[0] + srcW, decor.width) else loc[0] + srcW
              val bottom = if (decor != null) min(loc[1] + srcH, decor.height) else loc[1] + srcH
              if (win != null && decor != null && right - left >= 32 && bottom - top >= 32) {
                val srcRect = Rect(left, top, right, bottom)
                try {
                  PixelCopy.request(
                    win,
                    srcRect,
                    bmp,
                    { copyResult ->
                      val copiedOk = copyResult == PixelCopy.SUCCESS && !bitmapFingerprintAndBlank(bmp).second
                      if (copiedOk) {
                        finishWithBitmap(bmp, true)
                      } else {
                        finishWithBitmap(bmp, drawFallback(bmp))
                      }
                    },
                    mainHandler,
                  )
                  return
                } catch (_: Throwable) {
                  finishWithBitmap(bmp, drawFallback(bmp))
                  return
                }
              }
            }
            finishWithBitmap(bmp, drawFallback(bmp))
          }

          if (hadBubbles) {
            mainHandler.postDelayed({ runCaptureNow() }, 45L)
          } else {
            runCaptureNow()
          }
        }

        scheduleCaptureFn = { delayMs ->
          if (!closed.get() && translateEnabled) {
            pendingCaptureTask?.let { mainHandler.removeCallbacks(it) }
            val task = Runnable {
              pendingCaptureTask = null
              captureViewportForTranslate()
            }
            pendingCaptureTask = task
            mainHandler.postDelayed(task, delayMs)
          }
        }

        val translateBtn = Button(activity).apply {
          text = args.translateLabel.ifBlank { "AI" }
          isAllCaps = false
          textSize = 11.5f
          minWidth = 0
          minimumWidth = 0
          minHeight = (30 * density).toInt()
          minimumHeight = (30 * density).toInt()
          setPadding((9 * density).toInt(), (3 * density).toInt(), (9 * density).toInt(), (3 * density).toInt())
          layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
          ).apply {
            marginEnd = (4 * density).toInt()
          }
          styleTranslateBtn(this, false)
          setOnClickListener {
            if (!translateEnabled) {
              translateEnabled = true
              styleTranslateBtn(this, true)
              syncJsTranslateFlag(true)
              setBadge(args.translatingLabel.ifBlank { "Translating..." }, badgeActiveColor)
              translateSeq.incrementAndGet()
              overlayView.clear()
              scheduleCaptureFn?.invoke(120L)
            } else {
              translateEnabled = false
              styleTranslateBtn(this, false)
              syncJsTranslateFlag(false)
              cancelAndClearTranslate(reschedule = false)
              setBadge(defaultModeBadge, badgeIdleColor)
            }
          }
        }

        val translateSettingsBtn = Button(activity).apply {
          text = "\u2699"
          contentDescription = "AI Translate Settings"
          isAllCaps = false
          textSize = 14f
          minWidth = (30 * density).toInt()
          minimumWidth = (30 * density).toInt()
          minHeight = (30 * density).toInt()
          minimumHeight = (30 * density).toInt()
          setPadding((6 * density).toInt(), 0, (6 * density).toInt(), 0)
          layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
          ).apply {
            marginEnd = (2 * density).toInt()
          }
          background = GradientDrawable().apply {
            cornerRadius = 14f * density
            setColor(Color.parseColor("#262B38"))
          }
          setTextColor(Color.parseColor("#E5E7EB"))
          setOnClickListener { openTranslateSettings() }
        }

        val bookmarkBtn = Button(activity).apply {
          text = if (isBookmarked) args.bookmarkedLabel else args.bookmarkLabel
          isAllCaps = false
          textSize = 11.5f
          minWidth = 0
          minimumWidth = 0
          setPadding((6 * density).toInt(), 0, (6 * density).toInt(), 0)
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
          textSize = 11.5f
          minWidth = 0
          minimumWidth = 0
          setPadding((6 * density).toInt(), 0, (6 * density).toInt(), 0)
          setTextColor(Color.parseColor("#93C5FD"))
          setBackgroundColor(Color.TRANSPARENT)
          setOnClickListener { finishReader("normal_mode") }
        }

        topBar.addView(closeBtn)
        topBar.addView(titleCol)
        topBar.addView(translateBtn)
        topBar.addView(translateSettingsBtn)
        topBar.addView(bookmarkBtn)
        topBar.addView(normalBtn)

        val webContainer = FrameLayout(activity).apply {
          layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            0,
            1f,
          )
        }

        val wv = WebView(activity).apply {
          layoutParams = FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT,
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
        installPortraitLockOnWebView(wv)

        wv.addJavascriptInterface(
          object {
            @JavascriptInterface
            fun onInnerScroll() {
              mainHandler.post { onViewportMoved() }
            }
          },
          READER_TRANSLATE_JS_BRIDGE,
        )

        wv.setOnTouchListener { _, event ->
          when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
              isPointerDown = true
              touchDownX = event.x
              touchDownY = event.y
              if (translateEnabled && pendingCaptureTask != null) {
                pendingCaptureTask?.let { mainHandler.removeCallbacks(it) }
                pendingCaptureTask = null
                needsRecapture = true
              }
            }
            MotionEvent.ACTION_MOVE -> {
              if (translateEnabled &&
                (abs(event.x - touchDownX) > scrollTouchSlopPx || abs(event.y - touchDownY) > scrollTouchSlopPx)
              ) {
                touchDownX = event.x
                touchDownY = event.y
                onViewportMoved()
              }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
              isPointerDown = false
              if (translateEnabled && needsRecapture) {
                scheduleCaptureFn?.invoke(READER_TRANSLATE_SETTLE_MS)
              }
            }
          }
          false
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
          wv.setOnScrollChangeListener { view, scrollX, scrollY, oldScrollX, oldScrollY ->
            val targetWv = view as? WebView ?: return@setOnScrollChangeListener
            val contentH = (targetWv.contentHeight * targetWv.scale).coerceAtLeast(1f)
            val maxScroll = (contentH - targetWv.height).coerceAtLeast(1f)
            val ratio = (scrollY.toDouble() / maxScroll.toDouble()).coerceIn(0.0, 1.0)
            emitScrollRatioEvent(lastUrl, ratio)
            if (translateEnabled && (scrollY != oldScrollY || scrollX != oldScrollX)) {
              onViewportMoved()
            }
          }
        }

        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        cm.setAcceptThirdPartyCookies(wv, true)

        val innerScrollHookJs =
          "(function(){window.__rtmagaWvTranslateActive=" +
            "!!window.__rtmagaWvTranslateActive;if(window.__rtmagaWvScrollHook)return;window.__rtmagaWvScrollHook=1;var last=0;var fire=function(){if(!window.__rtmagaWvTranslateActive)return;var n=Date.now();if(n-last<150)return;last=n;try{window.$READER_TRANSLATE_JS_BRIDGE&&window.$READER_TRANSLATE_JS_BRIDGE.onInnerScroll();}catch(_){}};document.addEventListener('scroll',fire,{capture:true,passive:true});window.addEventListener('scroll',fire,{passive:true});if(window.visualViewport){window.visualViewport.addEventListener('resize',fire);window.visualViewport.addEventListener('scroll',fire);}})();"

        fun scheduleNavSync(view: WebView?, url: String?) {
          if (url.isNullOrBlank() || url == "about:blank") return
          val parsedNav = runCatching { Uri.parse(url) }.getOrNull() ?: return
          if (!isPublicHttpUri(parsedNav)) return
          if (!isSameOriginDomain(parsedNav.host, originHost)) return
          if (!url.equals(lastUrl, ignoreCase = true)) {
            lastScrollRatio = 0.0
          }
          lastUrl = url
          view?.evaluateJavascript("document.title || ''") { raw ->
            val decoded = try {
              if (raw == null || raw == "null") "" else org.json.JSONTokener(raw).nextValue().toString()
            } catch (_: Throwable) {
              ""
            }.trim()
            val candidateTitle = decoded.ifBlank { view.title?.trim().orEmpty() }
            if (isInterstitialTitle(candidateTitle)) {
              return@evaluateJavascript
            }
            val effectiveTitle = candidateTitle.ifBlank { lastTitle }
            lastTitle = effectiveTitle
            titleView.text = effectiveTitle
            pendingNavEmit?.let { mainHandler.removeCallbacks(it) }
            val navTask = Runnable { emitNavEvent(lastUrl, lastTitle, lastScrollRatio) }
            pendingNavEmit = navTask
            mainHandler.postDelayed(navTask, 600L)
          }
        }

        wv.webViewClient = object : WebViewClient() {
          override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
            val target = request?.url ?: return true
            if (request.isForMainFrame == false) {
              return false
            }
            if (!isPublicHttpUri(target)) {
              return true
            }
            val targetHost = normalizeOriginHost(target.host)
            if (isSameOriginDomain(targetHost, originHost)) {
              return false
            }
            if (!initialLoadCompleted && request.isRedirect && targetHost.isNotEmpty()) {
              originHost = targetHost
              initialServerRedirectHost = targetHost
              return false
            }
            return true
          }

          override fun onPageFinished(view: WebView?, url: String?) {
            super.onPageFinished(view, url)
            val finishedUri = url?.let { runCatching { Uri.parse(it) }.getOrNull() }
            if (finishedUri != null &&
              isPublicHttpUri(finishedUri) &&
              isSameOriginDomain(finishedUri.host, originHost) &&
              !isInterstitialTitle(view?.title?.trim().orEmpty())
            ) {
              initialLoadCompleted = true
            }
            view?.evaluateJavascript(innerScrollHookJs, null)
            syncJsTranslateFlag(translateEnabled)
            scheduleNavSync(view, url)
            if (translateEnabled) {
              needsRecapture = true
              cancelAndClearTranslate(reschedule = !isPointerDown, delayMs = 900L)
            }
          }

          override fun doUpdateVisitedHistory(view: WebView?, url: String?, isReload: Boolean) {
            super.doUpdateVisitedHistory(view, url, isReload)
            if (!isReload) {
              scheduleNavSync(view, url)
            }
          }

          override fun onRenderProcessGone(view: WebView?, detail: RenderProcessGoneDetail?): Boolean {
            finishReader("error", "WEBVIEW_UNAVAILABLE: render_process_gone")
            return true
          }
        }

        activeReaderTranslate.set(
          ActiveReaderTranslateSession(
            sessionId = readerSessionId,
            applyOverlay = { respSeq, renderJson, statusText, errorText ->
              if (closed.get() || !translateEnabled || respSeq != translateSeq.get().toLong()) {
                return@ActiveReaderTranslateSession
              }
              inFlightTranslate = false
              if (!errorText.isNullOrBlank()) {
                overlayView.clear()
                hasTranslateError = true
                setBadge(errorText, badgeErrorColor)
                return@ActiveReaderTranslateSession
              }
              hasTranslateError = false
              overlayView.setRenderJson(renderJson)
              setBadge(
                statusText.ifBlank { args.translateOnLabel.ifBlank { "AI Translate" } },
                badgeDoneColor,
              )
            },
            resumeFromSettings = { retranslateNow ->
              if (closed.get()) return@ActiveReaderTranslateSession
              runCatching { dialogRef?.show() }
              runCatching { webViewRef?.invalidate() }
              if (retranslateNow && !translateEnabled) {
                translateEnabled = true
                styleTranslateBtn(translateBtn, true)
                syncJsTranslateFlag(true)
              }
              if (translateEnabled || retranslateNow) {
                hasTranslateError = false
                overlayView.clear()
                setBadge(args.translatingLabel.ifBlank { "Translating..." }, badgeActiveColor)
                translateSeq.incrementAndGet()
                scheduleCaptureFn?.invoke(450L)
              }
            },
          ),
        )

        webContainer.addView(wv)
        webContainer.addView(overlayView)
        root.addView(topBar)
        root.addView(webContainer)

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
      var acquired = simpleWebPermit.tryAcquire(3, TimeUnit.SECONDS)
      if (!acquired) {
        activeLayer4Cancel.set(true)
        acquired = simpleWebPermit.tryAcquire(2, TimeUnit.SECONDS)
      }
      if (!acquired) {
        val staleKeys = simpleSessions.keys.toList()
        for (staleId in staleKeys) {
          val stale = simpleSessions.remove(staleId)
          if (stale != null) {
            stale.onAbort.getAndSet(null)?.invoke()
            stale.evalCallbacks.values.forEach { it.complete("") }
            stale.evalCallbacks.clear()
            val l = CountDownLatch(1)
            mainHandler.post {
              try {
                stale.webView?.let { wv ->
                  runCatching { wv.removeJavascriptInterface("RtMagaSimple") }
                  destroyWebViewSafely(wv)
                }
                stale.webView = null
              } finally {
                l.countDown()
              }
            }
            l.await(1500, TimeUnit.MILLISECONDS)
            releaseSimpleSessionPermit(stale)
          }
        }
        if (!simpleWebPermit.tryAcquire(2, TimeUnit.SECONDS)) {
          invoke.reject("webview busy timeout")
          return@execute
        }
      }
      var keepPermit = false
      val session = SimpleSession(args.sessionId)
      try {
        val loaded = CountDownLatch(1)
        val settled = AtomicBoolean(false)
        val pendingSettle = AtomicReference<Runnable?>(null)
        val earlyPollTask = AtomicReference<Runnable?>(null)
        session.onAbort.set {
          session.mainFrameError = "cancelled"
          pendingSettle.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
          earlyPollTask.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
          if (settled.compareAndSet(false, true)) {
            loaded.countDown()
          }
        }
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
            wv.settings.loadsImagesAutomatically = !args.lightweight
            wv.settings.blockNetworkImage = args.lightweight
            wv.settings.mediaPlaybackRequiresUserGesture = true
            wv.settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            if (args.userAgent.isNotBlank()) {
              wv.settings.userAgentString = args.userAgent
            }
            wv.visibility = View.VISIBLE
            wv.alpha = 0f
            wv.isClickable = false
            wv.isFocusable = false
            wv.isFocusableInTouchMode = false
            wv.descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
            wv.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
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
            val openedAtMs = System.currentTimeMillis()
            val transitionCheckJs = buildChallengeTransitionCheckJs()
            val earlyReadyJs = if (args.lightweight) {
              """
              (function(){
                try {
                  if (!/^https?:/i.test(location.href || '')) return '0';
                  const title = (document.title || '').toLowerCase();
                  const html = (document.documentElement && document.documentElement.innerHTML || '').toLowerCase();
                  const chl = title.includes('just a moment') || title.includes('attention required') || html.includes('_cf_chl_opt') || !!document.querySelector('#challenge-running,#challenge-stage,#challenge-form');
                  if (chl) return '0';
                  if (document.readyState !== 'complete' && document.readyState !== 'interactive') return '0';
                  const cap = Array.isArray(window.__rtmagaCapJson) ? window.__rtmagaCapJson.length : 0;
                  if (cap >= 1) return '1';
                  const chRx = /(?:chapter|chap|ch\.?\s*\d|episode|ep\.?\s*\d|stories\/|viewer\/|第\s*\d|話|话|화|chương|ตอน)/i;
                  const anchors = document.querySelectorAll('a[href]');
                  for (let i = 0; i < anchors.length; i++) {
                    const a = anchors[i];
                    if (chRx.test(a.getAttribute('href') || '') || chRx.test((a.textContent || '').trim())) {
                      return '1';
                    }
                  }
                  return '0';
                } catch (_) {
                  return '0';
                }
              })();
              """.trimIndent()
            } else {
              """
              (function(){
                try {
                  if (!/^https?:/i.test(location.href || '')) return '0';
                  const title = (document.title || '').toLowerCase();
                  const html = (document.documentElement && document.documentElement.innerHTML || '').toLowerCase();
                  const chl = title.includes('just a moment') || title.includes('attention required') || html.includes('_cf_chl_opt') || !!document.querySelector('#challenge-running,#challenge-stage,#challenge-form');
                  if (chl) return '0';
                  const nodes = document.querySelectorAll('a[href],img,[data-page],[data-page-number],[data-page-index]').length;
                  if (nodes < 8) return '0';
                  if (document.readyState === 'complete' || document.readyState === 'interactive') return '1';
                  return '0';
                } catch (_) {
                  return '0';
                }
              })();
              """.trimIndent()
            }
            fun scheduleEarlyReadyPoll(delayMs: Long) {
              val task = Runnable {
                if (settled.get()) return@Runnable
                val curWv = session.webView
                if (curWv == null) {
                  if (settled.compareAndSet(false, true)) loaded.countDown()
                  return@Runnable
                }
                val elapsed = System.currentTimeMillis() - openedAtMs
                if (elapsed >= 11_000L) return@Runnable
                curWv.evaluateJavascript(earlyReadyJs) { raw ->
                  if (settled.get()) return@evaluateJavascript
                  if (raw != null && raw.contains("1")) {
                    val finish = Runnable {
                      if (settled.compareAndSet(false, true)) loaded.countDown()
                    }
                    pendingSettle.getAndSet(finish)?.let { mainHandler.removeCallbacks(it) }
                    mainHandler.postDelayed(finish, if (args.lightweight) 50L else 200L)
                  } else {
                    scheduleEarlyReadyPoll(if (args.lightweight) 150L else 300L)
                  }
                }
              }
              earlyPollTask.getAndSet(task)?.let { mainHandler.removeCallbacks(it) }
              mainHandler.postDelayed(task, delayMs)
            }
            wv.webViewClient = object : WebViewClient() {
              override fun shouldInterceptRequest(
                view: WebView?,
                request: WebResourceRequest?,
              ): WebResourceResponse? {
                val req = request ?: return null
                val reqUri = req.url ?: return null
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
                if (args.lightweight && !req.isForMainFrame && shouldBlockLightweightSubresource(reqUri)) {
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
                pendingSettle.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                earlyPollTask.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                view?.evaluateJavascript(captureHookJs, null)
                if (!settled.get() && url != null && (url.startsWith("http://") || url.startsWith("https://"))) {
                  scheduleEarlyReadyPoll(if (args.lightweight) 250L else 600L)
                }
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
                    desc.contains("ERR_CONNECTION_CLOSED", ignoreCase = true) ||
                    desc.contains("ERR_CONNECTION_ABORTED", ignoreCase = true) ||
                    desc.contains("ERR_CONNECTION_REFUSED", ignoreCase = true) ||
                    desc.contains("ERR_EMPTY_RESPONSE", ignoreCase = true) ||
                    desc.contains("ERR_SSL_PROTOCOL_ERROR", ignoreCase = true) ||
                    desc.contains("ERR_NAME_NOT_RESOLVED", ignoreCase = true) ||
                    desc.contains("ERR_ADDRESS_UNREACHABLE", ignoreCase = true) ||
                    desc.contains("ERR_TUNNEL_CONNECTION_FAILED", ignoreCase = true) ||
                    desc.contains("ERR_INTERNET_DISCONNECTED", ignoreCase = true) ||
                    desc.contains("ERR_NETWORK_CHANGED", ignoreCase = true) ||
                    desc.contains("ERR_TIMED_OUT", ignoreCase = true) ||
                    code == ERROR_CONNECT ||
                    code == ERROR_TIMEOUT ||
                    code == ERROR_HOST_LOOKUP ||
                    code == ERROR_IO ||
                    code == ERROR_FAILED_SSL_HANDSHAKE
                  ) {
                    session.mainFrameError = "net_error $code $desc"
                    pendingSettle.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                    earlyPollTask.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                    if (settled.compareAndSet(false, true)) {
                      loaded.countDown()
                    }
                  }
                }
              }

              override fun onPageFinished(view: WebView?, url: String?) {
                if (settled.get() || url.isNullOrBlank() || url == "about:blank") return
                pendingSettle.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                earlyPollTask.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                fun scheduleCheck(delayMs: Long, checksLeft: Int) {
                  val task = Runnable {
                    if (settled.get()) return@Runnable
                    val curWv = session.webView
                    if (curWv == null) {
                      if (settled.compareAndSet(false, true)) loaded.countDown()
                      return@Runnable
                    }
                    curWv.evaluateJavascript(transitionCheckJs) { raw ->
                      if (settled.get()) return@evaluateJavascript
                      val isTransitioning = raw != null && raw.contains("1")
                      val elapsed = System.currentTimeMillis() - openedAtMs
                      val maxWait = if (args.lightweight) 1_800L else 3_500L
                      val stepDelay = if (args.lightweight) 220L else 350L
                      if (isTransitioning && checksLeft > 0 && elapsed < maxWait) {
                        scheduleCheck(stepDelay, checksLeft - 1)
                      } else if (settled.compareAndSet(false, true)) {
                        loaded.countDown()
                      }
                    }
                  }
                  pendingSettle.set(task)
                  mainHandler.postDelayed(task, delayMs)
                }
                scheduleCheck(if (args.lightweight) 50L else 180L, if (args.lightweight) 2 else 3)
              }

              override fun onRenderProcessGone(
                view: WebView?,
                detail: RenderProcessGoneDetail?,
              ): Boolean {
                session.mainFrameError = "WEBVIEW_UNAVAILABLE: render_process_gone"
                pendingSettle.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                earlyPollTask.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
                session.webView = null
                session.evalCallbacks.values.forEach { it.complete("") }
                session.evalCallbacks.clear()
                loaded.countDown()
                return true
              }
            }
            val root = activity.findViewById<ViewGroup>(android.R.id.content)
            val widthPx = if (args.lightweight) 1080 else VIEWPORT_WIDTH_PX
            val heightPx = if (args.lightweight) 1920 else VIEWPORT_HEIGHT_PX
            root.addView(wv, 0, ViewGroup.LayoutParams(widthPx, heightPx))
            session.webView = wv
            wv.loadUrl(args.url)
          } catch (t: Throwable) {
            initError.set("WEBVIEW_UNAVAILABLE: ${t.message ?: t}")
            loaded.countDown()
          }
        }
        val loadedInTime = loaded.await(if (args.lightweight) 7 else 10, TimeUnit.SECONDS)
        if (!loadedInTime && initError.get() == null && session.mainFrameError == null) {
          session.mainFrameError = "net_error timeout"
        }
        session.onAbort.set(null)
        settled.set(true)
        pendingSettle.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
        earlyPollTask.getAndSet(null)?.let { mainHandler.removeCallbacks(it) }
        val errMsg = initError.get() ?: session.mainFrameError
        if (errMsg != null) {
          val cleanupLatch = CountDownLatch(1)
          mainHandler.post {
            try {
              session.webView?.let { wv ->
                runCatching { wv.removeJavascriptInterface("RtMagaSimple") }
                destroyWebViewSafely(wv)
              }
              session.webView = null
            } finally {
              cleanupLatch.countDown()
            }
          }
          cleanupLatch.await(3, TimeUnit.SECONDS)
          simpleSessions.remove(args.sessionId)
          invoke.reject(errMsg)
        } else if (session.webView != null && simpleSessions[args.sessionId] === session) {
          keepPermit = true
          val res = JSObject()
          res.put("ok", true)
          invoke.resolve(res)
        } else {
          simpleSessions.remove(args.sessionId)
          invoke.reject("webOpen failed")
        }
      } catch (ex: Throwable) {
        session.onAbort.set(null)
        simpleSessions.remove(args.sessionId)
        invoke.reject(ex.message ?: ex.toString())
      } finally {
        if (!keepPermit) {
          releaseSimpleSessionPermit(session)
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
          val value = future.get(6, TimeUnit.SECONDS)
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
          val value = future.get(14, TimeUnit.SECONDS)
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
  private var pooledOffscreenUseCount: Int = 0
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

  private fun destroyWebViewSafely(wv: WebView) {
    runCatching { wv.webViewClient = WebViewClient() }
    runCatching { wv.webChromeClient = null }
    runCatching { wv.stopLoading() }
    runCatching { wv.onPause() }
    runCatching { (wv.parent as? ViewGroup)?.removeView(wv) }
    mainHandler.post {
      runCatching { wv.destroy() }
    }
  }

  private fun acquireManagedOffscreenWebView(userAgent: String, freshInstance: Boolean = false): WebView {
    idleTeardownTask?.let { mainHandler.removeCallbacks(it) }
    idleTeardownTask = null
    if (freshInstance || pooledOffscreenUseCount >= 3) {
      pooledOffscreenWebView?.let { old -> destroyWebViewSafely(old) }
      pooledOffscreenWebView = null
      pooledOffscreenUseCount = 0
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
    pooledOffscreenUseCount += 1
    configureHardenedOffscreenWebView(wv, userAgent)
    return wv
  }

  private fun releaseManagedOffscreenWebView(
    forceDestroy: Boolean = false,
    awaitCleanup: Boolean = false,
  ) {
    val shouldDestroyNow = forceDestroy || pooledOffscreenUseCount >= 3
    val destroyTask = Runnable {
      val wv = pooledOffscreenWebView
      pooledOffscreenWebView = null
      pooledOffscreenUseCount = 0
      idleTeardownTask = null
      if (wv != null) {
        destroyWebViewSafely(wv)
      }
    }
    idleTeardownTask?.let { mainHandler.removeCallbacks(it) }
    idleTeardownTask = null
    val onMainThread = Looper.myLooper() == Looper.getMainLooper()
    if (shouldDestroyNow) {
      if (onMainThread) {
        destroyTask.run()
      } else if (awaitCleanup) {
        val latch = CountDownLatch(1)
        mainHandler.post {
          try {
            destroyTask.run()
          } finally {
            latch.countDown()
          }
        }
        runCatching { latch.await(3, TimeUnit.SECONDS) }
      } else {
        mainHandler.post(destroyTask)
      }
    } else {
      val resetWork = Runnable {
        pooledOffscreenWebView?.let { wv ->
          runCatching { wv.stopLoading() }
          runCatching { wv.loadUrl("about:blank") }
        }
      }
      if (onMainThread) {
        resetWork.run()
      } else if (awaitCleanup) {
        val latch = CountDownLatch(1)
        mainHandler.post {
          try {
            resetWork.run()
          } finally {
            latch.countDown()
          }
        }
        runCatching { latch.await(3, TimeUnit.SECONDS) }
      } else {
        mainHandler.post(resetWork)
      }
      idleTeardownTask = destroyTask
      mainHandler.postDelayed(destroyTask, OFFSCREEN_WEBVIEW_IDLE_MS)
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
      if (!simpleWebPermit.tryAcquire(5, TimeUnit.SECONDS)) {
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
                  mainHandler.postDelayed({ loaded.countDown() }, 200L)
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
        loaded.await(10, TimeUnit.SECONDS)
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
                      mainHandler.postDelayed({ retryLoaded.countDown() }, 200L)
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
            retryLoaded.await(10, TimeUnit.SECONDS)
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

        var resLen = -1
        val deadline = System.currentTimeMillis() + 14_000L
        while (System.currentTimeMillis() < deadline) {
          if (activeLayer4Cancel.get()) {
            invoke.reject("cancelled")
            return@execute
          }
          val lenStr = evalJsSync(
            wv,
            "(function(){var v=window[$qResKey];return v!=null?String(v.length):'';})()",
            5L,
          )
          val parsedLen = lenStr?.trim()?.toIntOrNull()
          if (parsedLen != null && parsedLen >= 0) {
            resLen = parsedLen
            break
          }
          runCatching { Thread.sleep(80L) }
        }

        if (resLen <= 0) {
          evalJsSync(wv, "delete window[$qResKey];'1'", 3L)
          invoke.resolve(JSObject().apply { put("json", "{}") })
        } else if (resLen <= 524_288) {
          val resRaw = evalJsSync(
            wv,
            "(function(){var v=window[$qResKey]||'{}';delete window[$qResKey];return v;})()",
            10L,
          ) ?: "{}"
          invoke.resolve(JSObject().apply { put("json", resRaw) })
        } else {
          val outFile = File(activity.cacheDir, "rtmaga_l4_${resKey}.json")
          val chunkSize = 262_144
          try {
            FileOutputStream(outFile).bufferedWriter(Charsets.UTF_8).use { writer ->
              var offset = 0
              while (offset < resLen) {
                if (activeLayer4Cancel.get()) {
                  outFile.delete()
                  invoke.reject("cancelled")
                  return@execute
                }
                val end = (offset + chunkSize).coerceAtMost(resLen)
                val part = evalJsSync(
                  wv,
                  "(function(){var v=window[$qResKey];return v?v.slice($offset,$end):'';})()",
                  10L,
                ) ?: ""
                writer.write(part)
                offset = end
              }
            }
          } finally {
            evalJsSync(wv, "delete window[$qResKey];'1'", 3L)
          }
          invoke.resolve(JSObject().apply {
            put("json", "")
            put("filePath", outFile.absolutePath)
          })
        }
      } catch (t: Throwable) {
        invoke.reject(t.message ?: "layer4_collect_failed")
      } finally {
        releaseManagedOffscreenWebView(forceDestroy = activeLayer4Cancel.get(), awaitCleanup = true)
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
      if (!simpleWebPermit.tryAcquire(5, TimeUnit.SECONDS)) {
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
                  mainHandler.postDelayed({ loaded.countDown() }, 250L)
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
        loaded.await(10, TimeUnit.SECONDS)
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
                      mainHandler.postDelayed({ retryLoaded.countDown() }, 250L)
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
            retryLoaded.await(10, TimeUnit.SECONDS)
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
        releaseManagedOffscreenWebView(forceDestroy = true, awaitCleanup = true)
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
      if (!simpleWebPermit.tryAcquire(5, TimeUnit.SECONDS)) {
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
                mainHandler.postDelayed({ latch.countDown() }, 250L)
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

        loaded.await(10, TimeUnit.SECONDS)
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
            retryLoaded.await(10, TimeUnit.SECONDS)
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
        releaseManagedOffscreenWebView(forceDestroy = isC1b, awaitCleanup = true)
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
    if (session != null) {
      session.onAbort.getAndSet(null)?.invoke()
      session.evalCallbacks.values.forEach { it.complete("") }
      session.evalCallbacks.clear()
    }
    val latch = CountDownLatch(1)
    mainHandler.post {
      try {
        session?.webView?.let { wv ->
          runCatching { wv.removeJavascriptInterface("RtMagaSimple") }
          destroyWebViewSafely(wv)
        }
        session?.webView = null
      } finally {
        latch.countDown()
      }
    }
    ioExecutor.execute {
      latch.await(5, TimeUnit.SECONDS)
      if (session != null) {
        releaseSimpleSessionPermit(session)
      }
      val res = JSObject()
      res.put("ok", true)
      invoke.resolve(res)
    }
  }

  private fun installPortraitLockOnWebView(wv: WebView, hostRoot: ViewGroup? = null) {
    activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
    if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
      runCatching {
        WebViewCompat.addDocumentStartJavaScript(wv, PORTRAIT_LOCK_JS, setOf("*"))
      }
    }
    var customView: View? = null
    var customCallback: WebChromeClient.CustomViewCallback? = null
    wv.webChromeClient = object : WebChromeClient() {
      override fun onShowCustomView(view: View?, callback: CustomViewCallback?) {
        activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        if (view == null || hostRoot == null) {
          callback?.onCustomViewHidden()
          return
        }
        customView?.let { old -> runCatching { hostRoot.removeView(old) } }
        customView = view
        customCallback = callback
        hostRoot.addView(
          view,
          FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
          ),
        )
      }

      override fun onHideCustomView() {
        activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        customView?.let { old ->
          runCatching { hostRoot?.removeView(old) }
        }
        customView = null
        customCallback?.onCustomViewHidden()
        customCallback = null
      }

      override fun onCreateWindow(
        view: WebView?,
        isDialog: Boolean,
        isUserGesture: Boolean,
        resultMsg: Message?,
      ): Boolean = false
    }
  }

  private fun abortAllSimpleSessionsInternal() {
    val keys = simpleSessions.keys.toList()
    for (id in keys) {
      val session = simpleSessions.remove(id) ?: continue
      session.onAbort.getAndSet(null)?.invoke()
      session.evalCallbacks.values.forEach { it.complete("") }
      session.evalCallbacks.clear()
      mainHandler.post {
        session.webView?.let { wv ->
          runCatching { wv.removeJavascriptInterface("RtMagaSimple") }
          destroyWebViewSafely(wv)
        }
        session.webView = null
      }
      releaseSimpleSessionPermit(session)
    }
  }

  @Command
  fun abortEngineTuneWebView(invoke: Invoke) {
    abortEngineTuneSessions()
    val res = JSObject()
    res.put("ok", true)
    invoke.resolve(res)
  }

  private fun buildPickerModeGuardJs(selectMode: Boolean): String {
    val flag = if (selectMode) "true" else "false"
    return """(function(){
      window.__rtmagaPickerSelect = $flag;
      if (!window.__rtmagaPickerInstalled) {
        window.__rtmagaPickerInstalled = true;
        const guard = function(ev) {
          if (!window.__rtmagaPickerSelect) return;
          ev.preventDefault();
          ev.stopPropagation();
          ev.stopImmediatePropagation();
        };
        document.addEventListener('click', guard, true);
        document.addEventListener('auxclick', guard, true);
        document.addEventListener('submit', guard, true);
        document.addEventListener('contextmenu', guard, true);
      }
    })();"""
  }

  private fun buildPickerAutoScrollLazyJs(): String {
    return """(async function(){
      if (window.__rtmagaPickerLazyDone) return 'done';
      window.__rtmagaPickerLazyDone = true;
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const startY = window.scrollY || 0;
      const docH = Math.max(document.documentElement ? document.documentElement.scrollHeight : 0, document.body ? document.body.scrollHeight : 0);
      const step = Math.max(480, Math.floor((window.innerHeight || 800) * 0.85));
      for (let y = step; y < Math.min(docH, step * 8); y += step) {
        window.scrollTo(0, y);
        await sleep(160);
      }
      window.scrollTo(0, startY);
      return 'ok';
    })();"""
  }

  private fun buildPickerClearHighlightJs(): String {
    return """(function(){
      const ov = document.getElementById('__rtmaga_pick_ring');
      if (ov && ov.parentNode) ov.parentNode.removeChild(ov);
    })();"""
  }

  private fun buildPickElementAtPointJs(relX: Float, relY: Float, targetKey: String): String {
    val keyQuoted = JSONObject.quote(targetKey)
    val rx = relX.coerceIn(0f, 1f)
    val ry = relY.coerceIn(0f, 1f)
    return """(function(){
      try {
        const key = $keyQuoted;
        const vv = window.visualViewport;
        const cssX = vv ? (vv.offsetLeft + ($rx * vv.width)) : ($rx * (window.innerWidth || 1));
        const cssY = vv ? (vv.offsetTop + ($ry * vv.height)) : ($ry * (window.innerHeight || 1));
        let el = document.elementFromPoint(cssX, cssY);
        if (!el) return '';
        const pickAnchor = (node) => {
          if (key === 'story_images' || key === 'cover') {
            if (node.tagName === 'IMG') return node;
            const inner = node.querySelector && node.querySelector('img');
            if (inner) return inner;
            const near = node.closest && node.closest('picture,figure,a,div');
            if (near) {
              const ni = near.querySelector('img');
              if (ni) return ni;
            }
            return node;
          }
          if (key === 'manga_cards') {
            const card = node.closest && node.closest('article,li,.item,.card,.manga,.comic,.entry,a[href]');
            return card || node;
          }
          if (key === 'prev_chapter' || key === 'next_chapter' || key === 'home_button' || key === 'next_page' || key === 'chapter_list') {
            const link = node.closest && node.closest('a[href],button,[data-href]');
            return link || node;
          }
          if (key === 'search_box') {
            if (node.tagName === 'INPUT' || node.tagName === 'TEXTAREA') return node;
            const inp = node.closest && node.closest('form');
            const f = inp && inp.querySelector('input[type="search"],input[type="text"],input:not([type])');
            return f || node;
          }
          return node;
        };
        el = pickAnchor(el);
        const rect = el.getBoundingClientRect();
        let ring = document.getElementById('__rtmaga_pick_ring');
        if (!ring) {
          ring = document.createElement('div');
          ring.id = '__rtmaga_pick_ring';
          ring.style.position = 'fixed';
          ring.style.pointerEvents = 'none';
          ring.style.zIndex = '2147483646';
          ring.style.border = '3px solid #ef4444';
          ring.style.background = 'rgba(239,68,68,0.14)';
          ring.style.borderRadius = '6px';
          ring.style.boxSizing = 'border-box';
          document.documentElement.appendChild(ring);
        }
        ring.style.left = Math.max(0, Math.round(rect.left)) + 'px';
        ring.style.top = Math.max(0, Math.round(rect.top)) + 'px';
        ring.style.width = Math.max(16, Math.round(rect.width)) + 'px';
        ring.style.height = Math.max(16, Math.round(rect.height)) + 'px';
        const safeId = (s) => typeof s === 'string' && /^[A-Za-z_-][A-Za-z0-9_-]{0,63}$/.test(s);
        const dynClsRx = /(?:^|[-_])(?:[0-9]{3,}|[a-f0-9]{6,}|active|hover|focus|selected|lazy(?:load(?:ed|ing)?)?|loaded|loading|cached|show|open|visible)$|^ls-is-cached$/i;
        const perItemIdRx = /[_-]?\d+$/;
        const clsList = (node) => Array.from(node.classList || []).filter((c) => safeId(c) && !dynClsRx.test(c)).slice(0, 6);
        const tag = (el.tagName || '').toLowerCase();
        const classes = clsList(el);
        const idVal = safeId(el.id) ? el.id : '';
        const makeSel = (node, specific) => {
          const t = (node.tagName || '').toLowerCase();
          if (specific && safeId(node.id)) return '#' + node.id;
          const cl = clsList(node).slice(0, 2);
          return cl.length ? (t + '.' + cl.join('.')) : t;
        };
        const makeAncSel = (node) => {
          const t = (node.tagName || '').toLowerCase();
          const cl = clsList(node).slice(0, 2);
          if (cl.length) return t + '.' + cl.join('.');
          if (safeId(node.id) && !perItemIdRx.test(node.id)) return '#' + node.id;
          return t;
        };
        const ancestors = [];
        let p = el.parentElement;
        for (let depth = 0; p && depth < 4 && p !== document.body && p !== document.documentElement; depth++) {
          const as = makeAncSel(p);
          if (as && as !== 'div') ancestors.push(as);
          p = p.parentElement;
        }
        const generalSel = ancestors.length ? (ancestors[0] + ' ' + makeSel(el, false)) : makeSel(el, false);
        const specificSel = makeSel(el, true);
        const imgNode = el.tagName === 'IMG' ? el : (el.querySelector ? el.querySelector('img') : null);
        let imgUrl = '';
        if (imgNode) {
          imgUrl = imgNode.getAttribute('data-src') || imgNode.getAttribute('data-original') || imgNode.getAttribute('data-lazy-src') || imgNode.currentSrc || imgNode.getAttribute('src') || '';
        }
        if (!imgUrl) {
          const bg = getComputedStyle(el).backgroundImage || '';
          const m = bg.match(/url\(\s*['"]?([^'")\s]+)['"]?\s*\)/i);
          if (m && m[1]) imgUrl = m[1];
        }
        const aNode = el.tagName === 'A' ? el : (el.querySelector ? el.querySelector('a[href]') : (el.closest ? el.closest('a[href]') : null));
        const href = (aNode && (aNode.getAttribute('href') || aNode.href)) || el.getAttribute('data-href') || '';
        const textPreview = ((el.innerText || el.textContent || el.getAttribute('alt') || el.getAttribute('title') || '').replace(/\s+/g, ' ').trim()).slice(0, 160);
        return JSON.stringify({
          targetKey: key,
          selector: specificSel,
          generalSelector: generalSel,
          ancestorSelectors: ancestors,
          tagName: tag,
          href: href ? new URL(href, location.href).href : null,
          imageUrl: imgUrl ? new URL(imgUrl, location.href).href : null,
          textPreview: textPreview,
          width: Math.round(rect.width || 0),
          height: Math.round(rect.height || 0),
          domPath: ancestors.slice().reverse().concat([specificSel]).join(' > ').slice(0, 220),
          elementId: idVal || null,
          classTokens: classes
        });
      } catch (_) {
        return '';
      }
    })();"""
  }

  private class TargetCrosshairView(context: Context) : View(context) {
    private val d = context.resources.displayMetrics.density
    private val haloPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
      color = Color.argb(230, 255, 255, 255)
      style = Paint.Style.STROKE
      strokeWidth = 5f * d
      strokeCap = Paint.Cap.ROUND
    }
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
      color = Color.parseColor("#111111")
      style = Paint.Style.STROKE
      strokeWidth = 2.6f * d
      strokeCap = Paint.Cap.ROUND
    }
    private val dotHaloPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
      color = Color.argb(235, 255, 255, 255)
      style = Paint.Style.FILL
    }
    private val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
      color = Color.parseColor("#EF4444")
      style = Paint.Style.FILL
    }
    private val arcBounds = RectF()
    var hasTargetLock: Boolean = false
      set(value) {
        if (field != value) {
          field = value
          strokePaint.color = if (value) Color.parseColor("#EF4444") else Color.parseColor("#111111")
          invalidate()
        }
      }

    private fun drawReticle(canvas: Canvas, paint: Paint, cx: Float, cy: Float, radius: Float) {
      arcBounds.set(cx - radius, cy - radius, cx + radius, cy + radius)
      canvas.drawArc(arcBounds, 12f, 66f, false, paint)
      canvas.drawArc(arcBounds, 102f, 66f, false, paint)
      canvas.drawArc(arcBounds, 192f, 66f, false, paint)
      canvas.drawArc(arcBounds, 282f, 66f, false, paint)
      val inner = radius * 0.62f
      val outer = radius * 1.28f
      canvas.drawLine(cx, cy - outer, cx, cy - inner, paint)
      canvas.drawLine(cx, cy + inner, cx, cy + outer, paint)
      canvas.drawLine(cx - outer, cy, cx - inner, cy, paint)
      canvas.drawLine(cx + inner, cy, cx + outer, cy, paint)
    }

    override fun onDraw(canvas: Canvas) {
      super.onDraw(canvas)
      val cx = width / 2f
      val cy = height / 2f
      val radius = (minOf(width, height) / 2f) * 0.66f
      drawReticle(canvas, haloPaint, cx, cy, radius)
      drawReticle(canvas, strokePaint, cx, cy, radius)
      canvas.drawCircle(cx, cy, 4f * d, dotHaloPaint)
      canvas.drawCircle(cx, cy, 2.4f * d, dotPaint)
    }
  }

  @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
  @Command
  fun openTargetPickerSession(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(TargetPickerArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject("invalid args: ${ex.message}")
      return
    }
    val parsedUri = runCatching { Uri.parse(args.url) }.getOrNull()
    if (parsedUri == null || !isPublicHttpUri(parsedUri)) {
      invoke.reject("disallowed or non-public URL")
      return
    }
    val requiredCount = args.requiredCount.coerceIn(1, 2)
    val resolved = AtomicBoolean(false)
    val samples = mutableListOf<JSObject>()
    var isSelectMode = false

    mainHandler.post {
      val dp = { v: Int -> (v * activity.resources.displayMetrics.density).toInt() }
      activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
      val dialog = Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen)
      var webViewRef: WebView? = null

      fun finishPicker(cancelled: Boolean, crashed: Boolean = false, errorMsg: String? = null) {
        if (!resolved.compareAndSet(false, true)) return
        activeTargetPickerDismiss.set(null)
        val wv = webViewRef
        webViewRef = null
        val finalUrl = runCatching { wv?.url }.getOrNull()?.takeIf { !it.isNullOrBlank() } ?: args.url
        if (wv != null) {
          destroyWebViewSafely(wv)
        }
        runCatching { dialog.dismiss() }
        val arr = JSArray()
        for (s in samples) {
          arr.put(s)
        }
        val ret = JSObject()
        ret.put("cancelled", cancelled)
        ret.put("samples", arr)
        ret.put("finalUrl", finalUrl)
        ret.put("captchaDetected", false)
        ret.put("webviewCrashed", crashed)
        if (errorMsg != null) {
          ret.put("error", errorMsg)
        }
        invoke.resolve(ret)
      }

      activeTargetPickerDismiss.set {
        mainHandler.post { finishPicker(cancelled = true, errorMsg = "force_stopped") }
      }

      val root = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        setBackgroundColor(Color.parseColor("#111114"))
      }

      val topBar = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(10), dp(10), dp(10), dp(10))
        setBackgroundColor(Color.parseColor("#18181D"))
      }

      val cancelBtn = Button(activity).apply {
        text = args.cancelLabel.ifBlank { "Cancel" }
        textSize = 12f
        setOnClickListener { finishPicker(cancelled = true) }
      }

      val titleView = TextView(activity).apply {
        text = "${args.targetLabel} (0/$requiredCount)"
        setTextColor(Color.WHITE)
        textSize = 13f
        setTypeface(null, Typeface.BOLD)
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
        layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
          setMargins(dp(8), 0, dp(8), 0)
        }
      }

      val modeBtn = Button(activity).apply {
        text = args.browseLabel.ifBlank { "Browse" }
        textSize = 12f
        setTextColor(Color.WHITE)
        setBackgroundColor(Color.parseColor("#3F3F46"))
      }

      val doneBtn = Button(activity).apply {
        text = args.doneLabel.ifBlank { "Done" }
        textSize = 12f
        setTextColor(Color.WHITE)
        setBackgroundColor(Color.parseColor("#16A34A"))
      }

      topBar.addView(cancelBtn)
      topBar.addView(titleView)
      topBar.addView(modeBtn)
      topBar.addView(doneBtn)

      val webHost = FrameLayout(activity).apply {
        layoutParams = LinearLayout.LayoutParams(
          LinearLayout.LayoutParams.MATCH_PARENT,
          0,
          1f,
        )
      }

      val wv = WebView(activity).apply {
        layoutParams = FrameLayout.LayoutParams(
          FrameLayout.LayoutParams.MATCH_PARENT,
          FrameLayout.LayoutParams.MATCH_PARENT,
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
          allowFileAccess = false
          allowContentAccess = false
          if (args.userAgent.isNotBlank()) {
            userAgentString = args.userAgent
          }
        }
      }
      webViewRef = wv
      installPortraitLockOnWebView(wv, webHost)

      val crosshairSize = dp(64)
      val crosshair = TargetCrosshairView(activity).apply {
        layoutParams = FrameLayout.LayoutParams(crosshairSize, crosshairSize).apply {
          gravity = Gravity.TOP or Gravity.START
        }
        elevation = dp(12).toFloat()
      }

      var crosshairPositioned = false
      webHost.addOnLayoutChangeListener { _, left, top, right, bottom, _, _, _, _ ->
        val hostW = (right - left).toFloat()
        val hostH = (bottom - top).toFloat()
        if (hostW > 0f && hostH > 0f) {
          val maxX = (hostW - crosshair.width).coerceAtLeast(0f)
          val maxY = (hostH - crosshair.height).coerceAtLeast(0f)
          if (!crosshairPositioned) {
            crosshairPositioned = true
            crosshair.translationX = (maxX / 2f).coerceIn(0f, maxX)
            crosshair.translationY = (maxY * 0.42f).coerceIn(0f, maxY)
          } else {
            crosshair.translationX = crosshair.translationX.coerceIn(0f, maxX)
            crosshair.translationY = crosshair.translationY.coerceIn(0f, maxY)
          }
        }
      }

      fun decodeSample(raw: String?): JSObject? = runCatching {
        if (raw.isNullOrBlank() || raw == "null" || raw == "\"\"") {
          null
        } else {
          val unwrapped = JSONObject("{\"v\":$raw}").optString("v", "")
          if (unwrapped.isBlank()) null else JSObject(unwrapped)
        }
      }.getOrNull()

      fun isSameSample(a: JSObject, b: JSObject): Boolean {
        val imgA = a.optString("imageUrl", "")
        val imgB = b.optString("imageUrl", "")
        val hrefA = a.optString("href", "")
        val hrefB = b.optString("href", "")
        val pathA = a.optString("domPath", "")
        val pathB = b.optString("domPath", "")
        if (imgA.isNotBlank() && imgA == imgB && pathA == pathB) return true
        if (hrefA.isNotBlank() && hrefA == hrefB && pathA == pathB) return true
        return imgA == imgB && hrefA == hrefB && pathA == pathB &&
          a.optString("textPreview", "") == b.optString("textPreview", "")
      }

      fun probeCrosshairCenter(onResult: (JSObject?) -> Unit) {
        val hostW = webHost.width.toFloat()
        val hostH = webHost.height.toFloat()
        if (hostW <= 0f || hostH <= 0f) {
          onResult(null)
          return
        }
        val relX = ((crosshair.x + crosshair.width / 2f) / hostW).coerceIn(0f, 1f)
        val relY = ((crosshair.y + crosshair.height / 2f) / hostH).coerceIn(0f, 1f)
        wv.evaluateJavascript(buildPickElementAtPointJs(relX, relY, args.targetKey)) { raw ->
          if (resolved.get()) return@evaluateJavascript
          val decoded = decodeSample(raw)
          crosshair.hasTargetLock = decoded != null
          onResult(decoded)
        }
      }

      fun commitCrosshairSample() {
        probeCrosshairCenter { decoded ->
          if (decoded == null || resolved.get()) return@probeCrosshairCenter
          if (samples.isNotEmpty() && isSameSample(samples.last(), decoded)) {
            titleView.text = "${args.targetLabel} (${samples.size}/$requiredCount)"
            return@probeCrosshairCenter
          }
          samples.add(decoded)
          wv.evaluateJavascript(buildPickerClearHighlightJs(), null)
          crosshair.hasTargetLock = false
          titleView.text = "${args.targetLabel} (${samples.size}/$requiredCount)"
          if (samples.size >= requiredCount) {
            finishPicker(cancelled = false)
          } else {
            val maxY = (webHost.height - crosshair.height).toFloat().coerceAtLeast(0f)
            val nudge = dp(72).toFloat()
            crosshair.translationY = (crosshair.translationY + nudge).coerceAtMost(maxY)
            crosshair.post { probeCrosshairCenter { } }
          }
        }
      }

      doneBtn.setOnClickListener { commitCrosshairSample() }

      val touchSlop = ViewConfiguration.get(activity).scaledTouchSlop.toFloat()
      var dragDownRawX = 0f
      var dragDownRawY = 0f
      var dragStartTx = 0f
      var dragStartTy = 0f
      var dragMoved = false
      var lastLiveProbeMs = 0L

      crosshair.setOnTouchListener { v, ev ->
        when (ev.actionMasked) {
          MotionEvent.ACTION_DOWN -> {
            dragDownRawX = ev.rawX
            dragDownRawY = ev.rawY
            dragStartTx = v.translationX
            dragStartTy = v.translationY
            dragMoved = false
            v.parent?.requestDisallowInterceptTouchEvent(true)
            true
          }
          MotionEvent.ACTION_MOVE -> {
            val dx = ev.rawX - dragDownRawX
            val dy = ev.rawY - dragDownRawY
            if (!dragMoved && kotlin.math.hypot(dx.toDouble(), dy.toDouble()) > touchSlop) {
              dragMoved = true
            }
            val maxX = (webHost.width - v.width).toFloat().coerceAtLeast(0f)
            val maxY = (webHost.height - v.height).toFloat().coerceAtLeast(0f)
            v.translationX = (dragStartTx + dx).coerceIn(0f, maxX)
            v.translationY = (dragStartTy + dy).coerceIn(0f, maxY)
            val nowMs = System.currentTimeMillis()
            if (nowMs - lastLiveProbeMs >= 120L) {
              lastLiveProbeMs = nowMs
              probeCrosshairCenter { }
            }
            true
          }
          MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
            v.parent?.requestDisallowInterceptTouchEvent(false)
            probeCrosshairCenter { }
            v.performClick()
            true
          }
          else -> false
        }
      }

      val cm = CookieManager.getInstance()
      cm.setAcceptCookie(true)
      cm.setAcceptThirdPartyCookies(wv, true)

      modeBtn.setOnClickListener {
        isSelectMode = !isSelectMode
        modeBtn.text = if (isSelectMode) {
          args.selectLabel.ifBlank { "Select" }
        } else {
          args.browseLabel.ifBlank { "Browse" }
        }
        modeBtn.setBackgroundColor(
          if (isSelectMode) Color.parseColor("#2563EB") else Color.parseColor("#3F3F46")
        )
        wv.evaluateJavascript(buildPickerModeGuardJs(isSelectMode), null)
      }

      wv.webViewClient = object : WebViewClient() {
        override fun shouldOverrideUrlLoading(
          view: WebView?,
          request: WebResourceRequest?,
        ): Boolean {
          if (isSelectMode) return true
          val target = request?.url ?: return true
          return !isPublicHttpUri(target)
        }

        override fun onPageFinished(view: WebView?, url: String?) {
          super.onPageFinished(view, url)
          crosshair.hasTargetLock = false
          view?.evaluateJavascript(PORTRAIT_LOCK_JS, null)
          view?.evaluateJavascript(buildPickerModeGuardJs(isSelectMode), null)
          view?.evaluateJavascript(buildPickerAutoScrollLazyJs(), null)
        }

        override fun onRenderProcessGone(
          view: WebView?,
          detail: RenderProcessGoneDetail?,
        ): Boolean {
          finishPicker(cancelled = true, crashed = true, errorMsg = "webview_crash")
          return true
        }
      }

      webHost.addView(wv)
      webHost.addView(crosshair)
      root.addView(topBar)
      root.addView(webHost)
      dialog.setContentView(root)
      dialog.setOnKeyListener { _, keyCode, event ->
        if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
          if (!isSelectMode && wv.canGoBack()) {
            wv.goBack()
          } else {
            finishPicker(cancelled = true)
          }
          true
        } else {
          false
        }
      }
      dialog.setOnCancelListener { finishPicker(cancelled = true) }
      dialog.show()
      wv.loadUrl(args.url)
    }
  }
}
