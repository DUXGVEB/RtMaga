package com.rtmaga.reader

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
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
import android.widget.FrameLayout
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
    fun abortActiveSession() {
      val plugin = activePlugin.get() ?: return
      val current = activeSession.get() ?: return
      plugin.teardownSession(current, "error", "cancelled", "activity lifecycle teardown")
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
      cacheMode = WebSettings.LOAD_DEFAULT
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

    // Inject lightweight fetch/XHR hook before any page script executes.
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
        // Block SSRF redirects to loopback/private LAN or non-HTTP(S) schemes.
        return !isPublicHttpUri(target)
      }

      override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
        super.onPageStarted(view, url, favicon)
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
          view?.evaluateJavascript(hookScript, null)
        }
      }

      override fun onPageFinished(view: WebView?, url: String?) {
        super.onPageFinished(view, url)
        if (session.finished.get() || session.extractionStarted) return
        session.extractionStarted = true
        val finalUrl = url ?: args.url
        mainHandler.postDelayed({
          if (!session.finished.get()) {
            runExtractionDriver(session, view, finalUrl)
          }
        }, 700L)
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
          const step = Math.max(window.innerHeight || 960, 800);
          let y = 0;
          for (let s = 0; s < 40; s++) {
            if (window.__rtmagaCancel) break;
            const h = Math.max(document.body ? document.body.scrollHeight : 0, 1920);
            window.scrollTo(0, y);
            window.dispatchEvent(new Event('scroll'));
            await new Promise(r => setTimeout(r, 60));
            if (y >= Math.min(h, 120000)) break;
            y += step;
          }
          window.scrollTo(0, 0);
          await new Promise(r => setTimeout(r, 250));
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

  private fun isPublicHttpUri(uri: Uri): Boolean {
    val scheme = uri.scheme?.lowercase() ?: return false
    if (scheme != "http" && scheme != "https") return false
    val host = uri.host?.lowercase()?.trim() ?: return false
    if (host.isEmpty() || host == "localhost" || host.endsWith(".local") || host.endsWith(".internal")) {
      return false
    }
    if (host == "127.0.0.1" || host == "::1" || host == "0.0.0.0") return false
    if (host.startsWith("10.") || host.startsWith("192.168.") || host.startsWith("169.254.")) {
      return false
    }
    if (host.startsWith("172.")) {
      val second = host.split('.').getOrNull(1)?.toIntOrNull()
      if (second != null && second in 16..31) return false
    }
    // Literal IP check without triggering synchronous DNS inside WebView thread.
    val looksNumericIp = host.all { it.isDigit() || it == '.' || it == ':' }
    if (looksNumericIp) {
      val addr = runCatching { InetAddress.getByName(host) }.getOrNull() ?: return false
      if (addr.isAnyLocalAddress || addr.isLoopbackAddress || addr.isLinkLocalAddress || addr.isSiteLocalAddress) {
        return false
      }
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
}
