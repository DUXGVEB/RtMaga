package com.rtmaga.reader

import android.content.Context
import android.graphics.Bitmap
import android.net.http.SslError
import android.os.Build
import android.os.Message
import android.view.KeyEvent
import android.webkit.HttpAuthHandler
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileInputStream
import java.io.InputStream
import kotlin.math.min

class BgMediaWebViewClient(
  private val context: Context,
  private val delegate: WebViewClient,
) : WebViewClient() {

  override fun shouldInterceptRequest(
    view: WebView,
    request: WebResourceRequest,
  ): WebResourceResponse? {
    val uri = request.url
    if (request.isForMainFrame && delegate is RustWebViewClient &&
      uri?.host.equals("tauri.localhost", ignoreCase = true)
    ) {
      delegate.currentUrl = uri.toString()
    }
    if (uri?.host.equals("bgmedia.localhost", ignoreCase = true)) {
      return handleBgMediaRequest(request)
    }
    val response = delegate.shouldInterceptRequest(view, request)
    if (response != null && uri?.host.equals("img.localhost", ignoreCase = true)) {
      restoreCoverCacheControl(response)
    }
    return response
  }

  private fun restoreCoverCacheControl(response: WebResourceResponse) {
    val headers = response.responseHeaders ?: return
    val isCoverCacheable = headers.entries.any { (k, v) ->
      k.equals("X-RtMaga-Cache", ignoreCase = true) && v.equals("cover", ignoreCase = true)
    }
    if (!isCoverCacheable) return
    val updated = LinkedHashMap<String, String>(headers.size + 1)
    for ((k, v) in headers) {
      if (k.equals("X-RtMaga-Cache", ignoreCase = true) || k.equals("Cache-Control", ignoreCase = true)) {
        continue
      }
      updated[k] = v
    }
    updated["Cache-Control"] = "private, max-age=604800, immutable"
    response.responseHeaders = updated
  }

  private fun handleBgMediaRequest(request: WebResourceRequest): WebResourceResponse {
    val segments = request.url?.pathSegments ?: emptyList()
    if (segments.size != 2) {
      return emptyStatus(400, "Bad Request")
    }
    val scope = segments[0]
    val fileName = segments[1].trim()
    if (!isSafeBackgroundFilename(fileName)) {
      return emptyStatus(403, "Forbidden")
    }

    val subDir = when (scope) {
      "active" -> "background"
      "staging" -> "bg_staging"
      else -> return emptyStatus(404, "Not Found")
    }
    val cacheControl = if (scope == "active") {
      "private, max-age=31536000, immutable"
    } else {
      "no-store"
    }

    val dataDir = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
      context.dataDir
    } else {
      File(context.applicationInfo.dataDir)
    }
    val baseDir = File(dataDir, subDir)
    val targetFile = File(baseDir, fileName)
    val baseCanonical = runCatching { baseDir.canonicalFile }.getOrNull() ?: return emptyStatus(404, "Not Found")
    val fileCanonical = runCatching { targetFile.canonicalFile }.getOrNull() ?: return emptyStatus(404, "Not Found")
    if (!fileCanonical.path.startsWith(baseCanonical.path + File.separator)) {
      return emptyStatus(403, "Forbidden")
    }
    if (!fileCanonical.isFile || !fileCanonical.canRead()) {
      return emptyStatus(404, "Not Found")
    }

    val totalLen = fileCanonical.length()
    val mimeType = mimeForExtension(fileCanonical)

    if (request.method.equals("HEAD", ignoreCase = true)) {
      val headers = mapOf(
        "Accept-Ranges" to "bytes",
        "Content-Length" to totalLen.toString(),
        "Cache-Control" to cacheControl,
        "Access-Control-Allow-Origin" to "*",
      )
      return WebResourceResponse(
        mimeType,
        null,
        200,
        "OK",
        headers,
        ByteArrayInputStream(ByteArray(0)),
      )
    }

    val rangeHeader = request.requestHeaders?.entries
      ?.firstOrNull { it.key.equals("range", ignoreCase = true) }
      ?.value

    if (rangeHeader != null) {
      val parsedRange = parseHttpByteRange(rangeHeader, totalLen)
      if (parsedRange == null) {
        val headers = mapOf(
          "Content-Range" to "bytes */$totalLen",
          "Access-Control-Allow-Origin" to "*",
        )
        return WebResourceResponse(
          "text/plain",
          "UTF-8",
          416,
          "Range Not Satisfiable",
          headers,
          ByteArrayInputStream(ByteArray(0)),
        )
      }
      val (start, end) = parsedRange
      val chunkLen = end - start + 1L
      val headers = mapOf(
        "Accept-Ranges" to "bytes",
        "Content-Range" to "bytes $start-$end/$totalLen",
        "Content-Length" to chunkLen.toString(),
        "Cache-Control" to cacheControl,
        "Access-Control-Allow-Origin" to "*",
      )
      return WebResourceResponse(
        mimeType,
        null,
        206,
        "Partial Content",
        headers,
        RangeBoundedFileInputStream(fileCanonical, start, end),
      )
    }

    val headers = mapOf(
      "Accept-Ranges" to "bytes",
      "Content-Length" to totalLen.toString(),
      "Cache-Control" to cacheControl,
      "Access-Control-Allow-Origin" to "*",
    )
    return WebResourceResponse(
      mimeType,
      null,
      200,
      "OK",
      headers,
      FileInputStream(fileCanonical),
    )
  }

  private fun emptyStatus(code: Int, reason: String): WebResourceResponse {
    return WebResourceResponse(
      "text/plain",
      "UTF-8",
      code,
      reason,
      mapOf("Access-Control-Allow-Origin" to "*"),
      ByteArrayInputStream(ByteArray(0)),
    )
  }

  private fun isSafeBackgroundFilename(name: String): Boolean {
    if (name.isEmpty() || name.length > 128) return false
    if (name.startsWith('.') || name.contains("..")) return false
    return name.all { ch ->
      ch in 'a'..'z' || ch in 'A'..'Z' || ch in '0'..'9' || ch == '.' || ch == '_' || ch == '-'
    }
  }

  private fun mimeForExtension(file: File): String {
    return when (file.extension.lowercase()) {
      "jpg", "jpeg" -> "image/jpeg"
      "png" -> "image/png"
      "webp" -> "image/webp"
      "avif" -> "image/avif"
      "mp4", "m4v", "mov", "3gp" -> "video/mp4"
      "webm", "mkv" -> "video/webm"
      else -> "application/octet-stream"
    }
  }

  private fun parseHttpByteRange(header: String, totalLen: Long): Pair<Long, Long>? {
    if (totalLen <= 0L) return null
    val trimmed = header.trim()
    val spec = when {
      trimmed.startsWith("bytes=", ignoreCase = true) -> trimmed.substring(6)
      else -> return null
    }.substringBefore(',').trim()

    val dashIdx = spec.indexOf('-')
    if (dashIdx < 0) return null
    val startStr = spec.substring(0, dashIdx).trim()
    val endStr = spec.substring(dashIdx + 1).trim()
    val lastIdx = totalLen - 1L

    if (startStr.isEmpty()) {
      val suffix = endStr.toLongOrNull() ?: return null
      if (suffix <= 0L) return null
      val start = (totalLen - suffix).coerceAtLeast(0L)
      return start to lastIdx
    }

    val start = startStr.toLongOrNull() ?: return null
    if (start < 0L || start >= totalLen) return null
    val end = if (endStr.isEmpty()) {
      lastIdx
    } else {
      val reqEnd = endStr.toLongOrNull() ?: return null
      if (reqEnd < start) return null
      min(reqEnd, lastIdx)
    }
    return start to end
  }

  private class RangeBoundedFileInputStream(
    file: File,
    private val rangeStart: Long,
    private val rangeEnd: Long,
  ) : InputStream() {
    private val fis = FileInputStream(file)
    private var currentPos = 0L
    private var callerSkipped = false

    private fun ensurePositionedForRead() {
      if (!callerSkipped && currentPos < rangeStart) {
        fis.channel.position(rangeStart)
        currentPos = rangeStart
      }
    }

    override fun skip(n: Long): Long {
      if (n <= 0L) return 0L
      callerSkipped = true
      val limit = rangeEnd + 1L
      val target = min(currentPos + n, limit)
      val delta = target - currentPos
      if (delta <= 0L) return 0L
      fis.channel.position(target)
      currentPos = target
      return delta
    }

    override fun read(): Int {
      ensurePositionedForRead()
      if (currentPos > rangeEnd) return -1
      val b = fis.read()
      if (b >= 0) currentPos += 1L
      return b
    }

    override fun read(b: ByteArray, off: Int, len: Int): Int {
      if (len <= 0) return 0
      ensurePositionedForRead()
      val remaining = (rangeEnd + 1L) - currentPos
      if (remaining <= 0L) return -1
      val toRead = min(len.toLong(), remaining).toInt()
      val n = fis.read(b, off, toRead)
      if (n > 0) currentPos += n.toLong()
      return n
    }

    override fun available(): Int {
      val remaining = (rangeEnd + 1L) - currentPos
      if (remaining <= 0L) return 0
      return min(remaining, Int.MAX_VALUE.toLong()).toInt()
    }

    override fun close() {
      fis.close()
    }
  }

  override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
    return delegate.shouldOverrideUrlLoading(view, request)
  }

  @Suppress("DEPRECATION")
  @Deprecated("Deprecated in Java")
  override fun shouldOverrideUrlLoading(view: WebView, url: String): Boolean {
    return delegate.shouldOverrideUrlLoading(view, url)
  }

  override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
    delegate.onPageStarted(view, url, favicon)
  }

  override fun onPageFinished(view: WebView, url: String) {
    delegate.onPageFinished(view, url)
  }

  override fun onReceivedError(
    view: WebView,
    request: WebResourceRequest,
    error: WebResourceError,
  ) {
    delegate.onReceivedError(view, request, error)
  }

  @Suppress("DEPRECATION")
  @Deprecated("Deprecated in Java")
  override fun onReceivedError(
    view: WebView,
    errorCode: Int,
    description: String,
    failingUrl: String,
  ) {
    delegate.onReceivedError(view, errorCode, description, failingUrl)
  }

  override fun onReceivedHttpError(
    view: WebView,
    request: WebResourceRequest,
    errorResponse: WebResourceResponse,
  ) {
    delegate.onReceivedHttpError(view, request, errorResponse)
  }

  override fun onReceivedSslError(
    view: WebView,
    handler: SslErrorHandler,
    error: SslError,
  ) {
    delegate.onReceivedSslError(view, handler, error)
  }

  override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
    delegate.doUpdateVisitedHistory(view, url, isReload)
  }

  override fun onLoadResource(view: WebView, url: String) {
    delegate.onLoadResource(view, url)
  }

  override fun onPageCommitVisible(view: WebView, url: String) {
    delegate.onPageCommitVisible(view, url)
  }

  override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && delegate.onRenderProcessGone(view, detail)) {
      return true
    }
    android.util.Log.w("RtMagaMain", "main WebView renderer gone, preserving app process for recovery")
    view.post {
      runCatching {
        val target = view.url?.takeIf { it.isNotBlank() && it != "about:blank" } ?: "http://tauri.localhost/"
        view.loadUrl(target)
      }
    }
    return true
  }

  override fun onScaleChanged(view: WebView, oldScale: Float, newScale: Float) {
    delegate.onScaleChanged(view, oldScale, newScale)
  }

  override fun onUnhandledKeyEvent(view: WebView, event: KeyEvent) {
    delegate.onUnhandledKeyEvent(view, event)
  }

  override fun onReceivedHttpAuthRequest(
    view: WebView,
    handler: HttpAuthHandler,
    host: String,
    realm: String,
  ) {
    delegate.onReceivedHttpAuthRequest(view, handler, host, realm)
  }

  override fun onFormResubmission(view: WebView, dontResend: Message, resend: Message) {
    delegate.onFormResubmission(view, dontResend, resend)
  }
}
