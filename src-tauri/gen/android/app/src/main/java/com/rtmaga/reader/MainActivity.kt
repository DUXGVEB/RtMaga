package com.rtmaga.reader

import android.content.ComponentCallbacks2
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.ActivityResult
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.webkit.WebViewCompat
import org.json.JSONObject
import java.util.concurrent.Executors
import kotlin.math.roundToInt

class MainActivity : TauriActivity() {
  override val handleBackNavigation: Boolean = false

  private val mainHandler = Handler(Looper.getMainLooper())
  private val bgExecutor = Executors.newSingleThreadExecutor { runnable ->
    Thread(runnable, "rtmaga-main-bg").apply { isDaemon = true }
  }
  private var pendingSafOpenCallback: ((ActivityResult) -> Unit)? = null
  private var pendingSafCreateCallback: ((ActivityResult) -> Unit)? = null
  private lateinit var safOpenDocumentLauncher: ActivityResultLauncher<Intent>
  private lateinit var safCreateDocumentLauncher: ActivityResultLauncher<Intent>
  private var pendingLayoutReassert: Runnable? = null
  private var webViewRef: WebView? = null
  @Volatile
  private var pendingIncomingUrl: String? = null
  @Volatile
  private var pendingExtractionNav: Pair<String, String>? = null
  @Volatile
  private var pendingExtractionCancelJobId: String? = null
  private var immersiveEnabled: Boolean = true
  private var imeVisible: Boolean = false
  private var currentOrientationLock: String = "portrait"

  @Volatile
  private var cachedRealDeviceName: String = (Build.MODEL ?: "Android Device").trim().ifBlank { "Android Device" }
  @Volatile
  private var cachedAndroidSkin: String = "aosp"
  @Volatile
  private var lastPushedEnvSignature: String? = null

  @Volatile
  var lastCutoutTopDp: Int = 0
  @Volatile
  var lastCutoutBottomDp: Int = 0
  @Volatile
  var lastCutoutLeftDp: Int = 0
  @Volatile
  var lastCutoutRightDp: Int = 0
  @Volatile
  var lastGestureLeftDp: Int = 0
  @Volatile
  var lastGestureRightDp: Int = 0
  @Volatile
  var lastImeBottomDp: Int = 0

  private fun ensureIntentExtrasNonNull(target: Intent?) {
    if (target == null) return
    runCatching {
      if (target.extras == null) {
        target.putExtra("com.rtmaga.reader.EXTRA_GUARD", "")
      }
    }
  }

  override fun setIntent(newIntent: Intent?) {
    ensureIntentExtrasNonNull(newIntent)
    super.setIntent(newIntent)
  }

  fun launchSafOpenDocument(intent: Intent, callback: (ActivityResult) -> Unit) {
    pendingSafOpenCallback = callback
    safOpenDocumentLauncher.launch(intent)
  }

  fun launchSafCreateDocument(intent: Intent, callback: (ActivityResult) -> Unit) {
    pendingSafCreateCallback = callback
    safCreateDocumentLauncher.launch(intent)
  }

  private fun sanitizeResultIntent(result: ActivityResult): ActivityResult {
    runCatching {
      val data = result.data
      if (data != null && data.extras == null) {
        data.replaceExtras(Bundle())
      }
    }
    return result
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    runCatching { WebView.enableSlowWholeDocumentDraw() }
    ensureIntentExtrasNonNull(intent)
    super.setIntent(intent)
    safOpenDocumentLauncher = registerForActivityResult(
      ActivityResultContracts.StartActivityForResult()
    ) { result ->
      val cb = pendingSafOpenCallback
      pendingSafOpenCallback = null
      cb?.invoke(sanitizeResultIntent(result))
    }
    safCreateDocumentLauncher = registerForActivityResult(
      ActivityResultContracts.StartActivityForResult()
    ) { result ->
      val cb = pendingSafCreateCallback
      pendingSafCreateCallback = null
      cb?.invoke(sanitizeResultIntent(result))
    }
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
    requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
    ReadingProgressPlugin.captureIntent(intent)
    captureIncomingUrlIntent(intent)
    captureExtractionIntent(intent)
    ensureIntentExtrasNonNull(intent)

    configureCutoutAndWindow()
    attachInsetsListener()
    registerBackHandler()
    applyImmersiveMode()
    bgExecutor.execute {
      cachedAndroidSkin = computeAndroidSkin()
      cachedRealDeviceName = computeRealDeviceName()
    }
  }

  private fun scheduleLayoutReassert(
    delayMs: Long,
    orientationChanged: Boolean = false,
    relayout: Boolean = false,
  ) {
    pendingLayoutReassert?.let { mainHandler.removeCallbacks(it) }
    val task = Runnable {
      pendingLayoutReassert = null
      if (!imeVisible) {
        applyImmersiveMode()
      }
      if (relayout) {
        webViewRef?.requestLayout()
        window.decorView.requestApplyInsets()
      }
      pushEnvToWebView(orientationChanged = orientationChanged)
    }
    pendingLayoutReassert = task
    mainHandler.postDelayed(task, delayMs)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    webViewRef = webView
    ReadingProgressPlugin.attachWebView(webView)
    flushPendingIncomingUrl(webView)
    flushPendingExtractionIntent(webView)
    webView.isVerticalScrollBarEnabled = false
    webView.isHorizontalScrollBarEnabled = false
    webView.settings.mediaPlaybackRequiresUserGesture = false
    webView.post { installBgMediaInterceptor(webView) }
    scheduleLayoutReassert(delayMs = 140L, orientationChanged = false, relayout = false)
  }

  private fun installBgMediaInterceptor(webView: WebView) {
    runCatching {
      val existing = WebViewCompat.getWebViewClient(webView)
      if (existing is RustWebViewClient && existing.currentUrl == "about:blank") {
        val liveUrl = webView.url
        if (!liveUrl.isNullOrBlank() && liveUrl != "about:blank") {
          existing.currentUrl = liveUrl
        }
      }
      if (existing !is BgMediaWebViewClient) {
        webView.webViewClient = BgMediaWebViewClient(applicationContext, existing)
      }
    }
  }

  override fun onNewIntent(intent: Intent) {
    ensureIntentExtrasNonNull(intent)
    super.onNewIntent(intent)
    setIntent(intent)
    runCatching {
      ReadingProgressPlugin.handleIncomingIntent(this, intent, webViewRef)
    }
    captureIncomingUrlIntent(intent)
    captureExtractionIntent(intent)
    webViewRef?.let {
      flushPendingIncomingUrl(it)
      flushPendingExtractionIntent(it)
    }
  }

  private fun extractIncomingUrlFromIntent(target: Intent?): String? {
    if (target == null) return null
    val action = target.action ?: return null
    return when (action) {
      Intent.ACTION_VIEW -> {
        val data = target.dataString?.trim().orEmpty()
        if (data.startsWith("rtmaga://", ignoreCase = true) ||
          data.startsWith("http://", ignoreCase = true) ||
          data.startsWith("https://", ignoreCase = true)
        ) {
          data
        } else {
          null
        }
      }
      Intent.ACTION_SEND -> {
        val shared = target.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
        shared.takeIf { it.isNotEmpty() }
      }
      else -> null
    }
  }

  private fun captureIncomingUrlIntent(target: Intent?) {
    val raw = extractIncomingUrlFromIntent(target) ?: return
    pendingIncomingUrl = raw
    runCatching {
      if (target?.action == Intent.ACTION_SEND) {
        target.removeExtra(Intent.EXTRA_TEXT)
      } else if (target?.action == Intent.ACTION_VIEW) {
        target.data = null
      }
    }
  }

  private fun flushPendingIncomingUrl(webView: WebView) {
    val raw = pendingIncomingUrl ?: return
    val quoted = JSONObject.quote(raw)
    val js = """
      (function(){
        try {
          var url = $quoted;
          window.__rtmagaPendingIncomingUrl = url;
          window.dispatchEvent(new CustomEvent('rtmaga:incoming-url', { detail: { url: url } }));
        } catch (e) {}
      })();
    """.trimIndent()
    mainHandler.postDelayed({
      runCatching {
        webView.evaluateJavascript(js, null)
        pendingIncomingUrl = null
      }
    }, 240L)
  }

  private fun captureExtractionIntent(target: Intent?) {
    if (target == null) return
    if (target.action == DownloadKeepAliveService.ACTION_CANCEL_EXTRACTION) {
      val jid = target.getStringExtra(DownloadKeepAliveService.EXTRA_JOB_ID)?.trim().orEmpty()
      pendingExtractionCancelJobId = jid
      runCatching { target.removeExtra(DownloadKeepAliveService.EXTRA_JOB_ID) }
      return
    }
    val nav = target.getStringExtra(DownloadKeepAliveService.EXTRA_EXTRACTION_NAV)?.trim().orEmpty()
    if (nav.isNotEmpty()) {
      val jid = target.getStringExtra(DownloadKeepAliveService.EXTRA_JOB_ID)?.trim().orEmpty()
      pendingExtractionNav = nav to jid
      runCatching {
        target.removeExtra(DownloadKeepAliveService.EXTRA_EXTRACTION_NAV)
        target.removeExtra(DownloadKeepAliveService.EXTRA_JOB_ID)
      }
    }
  }

  private fun flushPendingExtractionIntent(webView: WebView) {
    val navPair = pendingExtractionNav
    if (navPair != null) {
      pendingExtractionNav = null
      val detail = JSONObject().apply {
        put("target", navPair.first)
        put("jobId", navPair.second)
      }.toString()
      val js = """
        (function(){
          try {
            var d = $detail;
            window.__rtmagaPendingExtractionNav = d;
            window.dispatchEvent(new CustomEvent('rtmaga:extraction-nav', { detail: d }));
          } catch (_) {}
        })();
      """.trimIndent()
      mainHandler.postDelayed({ runCatching { webView.evaluateJavascript(js, null) } }, 220L)
    }
    val cancelJid = pendingExtractionCancelJobId
    if (cancelJid != null) {
      pendingExtractionCancelJobId = null
      val detail = JSONObject().apply { put("jobId", cancelJid) }.toString()
      val js = """
        (function(){
          try {
            window.dispatchEvent(new CustomEvent('rtmaga:extraction-cancel-request', { detail: $detail }));
          } catch (_) {}
        })();
      """.trimIndent()
      mainHandler.postDelayed({ runCatching { webView.evaluateJavascript(js, null) } }, 220L)
    }
  }

  fun dispatchWebEvent(eventName: String, detailJson: String) {
    val quotedName = JSONObject.quote(eventName)
    val js = "(function(){try{window.dispatchEvent(new CustomEvent($quotedName,{detail:$detailJson}));}catch(_){}})();"
    mainHandler.post {
      runCatching {
        webViewRef?.evaluateJavascript(js, null)
      }
    }
  }

  @Suppress("DEPRECATION")
  override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
    runCatching {
      if (data != null && data.extras == null) {
        data.replaceExtras(Bundle())
      }
    }
    try {
      super.onActivityResult(requestCode, resultCode, data)
    } catch (ex: NullPointerException) {
      android.util.Log.w("RtMagaMain", "Suppressed null Bundle/Intent NPE in onActivityResult(rc=$requestCode): ${ex.message}")
    }
  }

  override fun onStart() {
    ensureIntentExtrasNonNull(intent)
    super.onStart()
  }

  override fun onStop() {
    super.onStop()
    if (isFinishing) {
      OffscreenWebViewPlugin.abortActiveSession(includeInteractive = true)
      val appCtx = applicationContext
      bgExecutor.execute { StorageCleaner.purgeTransientPageCache(appCtx) }
    } else if (!isChangingConfigurations && !DownloadKeepAliveService.isRunning) {
      OffscreenWebViewPlugin.abortActiveSession(includeInteractive = false)
    }
  }

  override fun onResume() {
    ensureIntentExtrasNonNull(intent)
    super.onResume()
    scheduleLayoutReassert(delayMs = 120L, orientationChanged = false, relayout = false)
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus && !imeVisible) {
      applyImmersiveMode()
    }
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    configureCutoutAndWindow()
    applyImmersiveMode()
    webViewRef?.requestLayout()
    window.decorView.requestApplyInsets()
    scheduleLayoutReassert(delayMs = 180L, orientationChanged = true, relayout = true)
  }

  override fun onDestroy() {
    pendingLayoutReassert = null
    pendingSafOpenCallback = null
    pendingSafCreateCallback = null
    mainHandler.removeCallbacksAndMessages(null)
    OffscreenWebViewPlugin.abortActiveSession(includeInteractive = true)
    val appCtx = applicationContext
    bgExecutor.execute { StorageCleaner.purgeTransientPageCache(appCtx) }
    restoreSystemBars()
    super.onDestroy()
  }

  override fun onTrimMemory(level: Int) {
    super.onTrimMemory(level)
    @Suppress("DEPRECATION")
    if (level >= ComponentCallbacks2.TRIM_MEMORY_MODERATE) {
      OffscreenWebViewPlugin.abortActiveSession()
    }
    @Suppress("DEPRECATION")
    if (level >= ComponentCallbacks2.TRIM_MEMORY_COMPLETE) {
      webViewRef?.clearCache(false)
    }
  }

  override fun onLowMemory() {
    super.onLowMemory()
    OffscreenWebViewPlugin.abortActiveSession()
  }

  private fun configureCutoutAndWindow() {
    WindowCompat.setDecorFitsSystemWindows(window, false)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      val lp = window.attributes
      lp.layoutInDisplayCutoutMode =
        WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
      window.attributes = lp
    } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      val lp = window.attributes
      lp.layoutInDisplayCutoutMode =
        WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
      window.attributes = lp
    }
  }

  fun setImmersiveEnabled(enabled: Boolean) {
    if (immersiveEnabled == enabled && !imeVisible) {
      val rootInsets = ViewCompat.getRootWindowInsets(window.decorView)
      val barsVisible = rootInsets?.isVisible(WindowInsetsCompat.Type.systemBars())
      if (barsVisible != null && barsVisible == !enabled) {
        return
      }
    }
    immersiveEnabled = enabled
    runOnUiThread {
      if (enabled) {
        applyImmersiveMode()
      } else {
        restoreSystemBars()
      }
    }
  }

  fun applyImmersiveMode() {
    if (!immersiveEnabled || imeVisible) return
    val rootInsets = ViewCompat.getRootWindowInsets(window.decorView)
    if (rootInsets != null && !rootInsets.isVisible(WindowInsetsCompat.Type.systemBars())) {
      return
    }
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    controller.systemBarsBehavior =
      WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    controller.hide(WindowInsetsCompat.Type.systemBars())
  }

  private fun restoreSystemBars() {
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    controller.show(WindowInsetsCompat.Type.systemBars())
  }

  fun setOrientationLockMode(mode: String): Boolean {
    currentOrientationLock = "portrait"
    return try {
      runOnUiThread {
        requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        scheduleLayoutReassert(delayMs = 160L, orientationChanged = true, relayout = true)
      }
      true
    } catch (_: Exception) {
      false
    }
  }

  fun getOrientationLockMode(): String = currentOrientationLock

  private fun attachInsetsListener() {
    ViewCompat.setOnApplyWindowInsetsListener(window.decorView) { view, insets ->
      val density = resources.displayMetrics.density.coerceAtLeast(1f)
      val cutout = insets.getInsets(WindowInsetsCompat.Type.displayCutout())
      val statusBars = insets.getInsets(WindowInsetsCompat.Type.statusBars())
      val navBars = insets.getInsets(WindowInsetsCompat.Type.navigationBars())
      val gestures = insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.systemGestures())
      val ime = insets.getInsets(WindowInsetsCompat.Type.ime())

      val wasImeVisible = imeVisible
      imeVisible = ime.bottom > 0

      val safeTopPx = maxOf(cutout.top, statusBars.top)
      val safeBottomPx = maxOf(cutout.bottom, navBars.bottom)
      val safeLeftPx = maxOf(cutout.left, navBars.left)
      val safeRightPx = maxOf(cutout.right, navBars.right)

      lastCutoutTopDp = (safeTopPx / density).roundToInt()
      lastCutoutBottomDp = (safeBottomPx / density).roundToInt()
      lastCutoutLeftDp = (safeLeftPx / density).roundToInt()
      lastCutoutRightDp = (safeRightPx / density).roundToInt()
      lastGestureLeftDp = (gestures.left / density).roundToInt().coerceAtMost(36)
      lastGestureRightDp = (gestures.right / density).roundToInt().coerceAtMost(36)
      lastImeBottomDp = (ime.bottom / density).roundToInt()

      if (wasImeVisible && !imeVisible && immersiveEnabled) {
        scheduleLayoutReassert(delayMs = 100L, orientationChanged = false, relayout = false)
      }
      if (wasImeVisible != imeVisible) {
        webViewRef?.requestLayout()
      }

      pushEnvToWebView(orientationChanged = false)
      ViewCompat.onApplyWindowInsets(view, insets)
    }
  }

  private fun registerBackHandler() {
    onBackPressedDispatcher.addCallback(
      this,
      object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
          val wv = webViewRef
          if (wv == null) {
            moveTaskToBack(true)
            return
          }
          wv.evaluateJavascript(
            "(function(){try{return window.__rtmagaBackPress ? window.__rtmagaBackPress() : 'exit';}catch(e){return 'exit';}})()"
          ) { result ->
            val cleaned = result?.trim('"') ?: "exit"
            if (cleaned == "exit") {
              runOnUiThread {
                restoreSystemBars()
                moveTaskToBack(true)
              }
            }
          }
        }
      }
    )
  }

  fun detectRealDeviceName(): String = cachedRealDeviceName

  private fun computeRealDeviceName(): String {
    val fromGlobal = try {
      Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)
    } catch (_: Exception) {
      null
    }
    if (!fromGlobal.isNullOrBlank()) {
      return fromGlobal.trim()
    }
    val fromBt = try {
      Settings.Secure.getString(contentResolver, "bluetooth_name")
    } catch (_: Exception) {
      null
    }
    if (!fromBt.isNullOrBlank()) {
      return fromBt.trim()
    }
    val manu = (Build.MANUFACTURER ?: "").trim()
    val model = (Build.MODEL ?: "").trim()
    return when {
      model.isBlank() -> "Android Device"
      manu.isBlank() || model.startsWith(manu, ignoreCase = true) -> model
      else -> "${manu.replaceFirstChar { it.uppercaseChar() }} $model"
    }
  }

  fun setKeepScreenOnEnabled(enabled: Boolean) {
    runOnUiThread {
      if (enabled) {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      } else {
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      }
    }
  }

  fun detectAndroidSkin(): String = cachedAndroidSkin

  private fun computeAndroidSkin(): String {
    val manu = (Build.MANUFACTURER ?: "").lowercase()
    val brand = (Build.BRAND ?: "").lowercase()
    val miuiOs = getSystemProperty("ro.mi.os.version.name")
    if (!miuiOs.isNullOrBlank()) return "hyperos"
    val miuiVer = getSystemProperty("ro.miui.ui.version.name")
    if (!miuiVer.isNullOrBlank() || manu.contains("xiaomi") || brand.contains("redmi") || brand.contains("poco")) {
      return "miui"
    }
    if (manu.contains("samsung") || !getSystemProperty("ro.build.version.oneui").isNullOrBlank()) {
      return "oneui"
    }
    if (!getSystemProperty("ro.build.version.oplusrom").isNullOrBlank() || manu.contains("oppo") || brand.contains("realme") || brand.contains("oneplus")) {
      return "coloros"
    }
    if (!getSystemProperty("ro.vivo.os.version").isNullOrBlank() || manu.contains("vivo") || brand.contains("iqoo")) {
      return "originos"
    }
    return "aosp"
  }

  private fun getSystemProperty(key: String): String? {
    return try {
      val cls = Class.forName("android.os.SystemProperties")
      val getMethod = cls.getMethod("get", String::class.java, String::class.java)
      (getMethod.invoke(null, key, "") as? String)?.takeIf { it.isNotBlank() }
    } catch (_: Exception) {
      null
    }
  }

  fun buildDeviceEnvJson(): JSONObject {
    val dm = resources.displayMetrics
    val density = dm.density.coerceAtLeast(1f)
    val orientation = if (resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE) {
      "landscape"
    } else {
      "portrait"
    }

    val insetsObj = JSONObject().apply {
      put("cutoutTop", lastCutoutTopDp)
      put("cutoutBottom", lastCutoutBottomDp)
      put("cutoutLeft", lastCutoutLeftDp)
      put("cutoutRight", lastCutoutRightDp)
      put("gestureLeft", lastGestureLeftDp)
      put("gestureRight", lastGestureRightDp)
      put("imeBottom", lastImeBottomDp)
    }

    return JSONObject().apply {
      put("platform", "android")
      put("sdkInt", Build.VERSION.SDK_INT)
      put("manufacturer", Build.MANUFACTURER ?: "")
      put("model", Build.MODEL ?: "")
      put("skin", detectAndroidSkin())
      put("realDeviceName", detectRealDeviceName())
      put("orientation", orientation)
      put("orientationLock", currentOrientationLock)
      put("viewportWidthDp", (dm.widthPixels / density).roundToInt())
      put("viewportHeightDp", (dm.heightPixels / density).roundToInt())
      put("immersive", immersiveEnabled)
      put("insets", insetsObj)
    }
  }

  private fun pushEnvToWebView(orientationChanged: Boolean) {
    val wv = webViewRef ?: return
    val json = buildDeviceEnvJson().toString()
    val sig = "$orientationChanged|$json"
    if (!orientationChanged && sig == lastPushedEnvSignature) {
      return
    }
    lastPushedEnvSignature = sig
    val eventName = if (orientationChanged) "rtmaga:orientation-changed" else "rtmaga:env-changed"
    val js = """
      (function(){
        try {
          var env = $json;
          window.__rtmagaDeviceEnv = env;
          var root = document.documentElement;
          root.style.setProperty('--safe-top', env.insets.cutoutTop + 'px');
          root.style.setProperty('--safe-bottom', env.insets.cutoutBottom + 'px');
          root.style.setProperty('--safe-left', env.insets.cutoutLeft + 'px');
          root.style.setProperty('--safe-right', env.insets.cutoutRight + 'px');
          root.style.setProperty('--gesture-left', env.insets.gestureLeft + 'px');
          root.style.setProperty('--gesture-right', env.insets.gestureRight + 'px');
          root.style.setProperty('--ime-bottom', env.insets.imeBottom + 'px');
          window.dispatchEvent(new CustomEvent('$eventName', { detail: env }));
        } catch (e) {}
      })();
    """.trimIndent()
    runOnUiThread {
      wv.evaluateJavascript(js, null)
    }
  }
}
