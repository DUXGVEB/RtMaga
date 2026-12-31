package com.rtmaga.reader

import android.app.ActivityManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import android.os.PowerManager
import android.os.Process
import android.os.StatFs
import android.util.Log
import com.google.ai.edge.litertlm.Backend
import com.google.ai.edge.litertlm.Contents
import com.google.ai.edge.litertlm.Conversation
import com.google.ai.edge.litertlm.ConversationConfig
import com.google.ai.edge.litertlm.Engine
import com.google.ai.edge.litertlm.EngineConfig
import com.google.ai.edge.litertlm.NoRepeatNgramConfig
import com.google.ai.edge.litertlm.RepetitionPenaltyConfig
import com.google.ai.edge.litertlm.SamplerConfig
import com.google.ai.edge.litertlm.ThinkingConfig
import java.io.BufferedInputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

internal data class LocalNmtPackSpec(
  val id: String,
  val fileName: String,
  val url: String,
  val expectedBytes: Long,
  val sha256: String,
  val minFreeBytes: Long,
  val maxContextTokens: Int,
  val repetitionPenalty: Float,
  val disableThinking: Boolean,
)

internal data class LocalNmtStatusSnapshot(
  val downloadedPacks: List<String>,
  val downloadingPackId: String?,
  val phase: String,
  val progressPercent: Int,
  val downloadedBytes: Long,
  val totalBytes: Long,
  val error: String?,
  val deviceTotalRamMb: Long,
  val availableStorageMb: Long,
)

internal object LocalQwenNmtEngine {
  private const val TAG = "LocalQwenNmtEngine"
  const val PACK_MLKIT_FAST = "mlkit_fast"
  const val PACK_QWEN3_06B = "qwen3_06b"
  const val PACK_HYMT3_18B = "hymt3_18b"

  private const val MODELS_SUBDIR = "local_nmt_models"
  private const val CACHE_SUBDIR = "litert_lm_cache"
  private const val MAX_REDIRECTS = 8
  private const val MIN_HEADROOM_BYTES = 256L * 1024L * 1024L
  private const val GPU_CACHE_MIN_FREE_BYTES = 256L * 1024L * 1024L
  private const val IDLE_RELEASE_MS = 90_000L

  private val LITERT_PACK_SPECS: Map<String, LocalNmtPackSpec> = linkedMapOf(
    PACK_QWEN3_06B to LocalNmtPackSpec(
      id = PACK_QWEN3_06B,
      fileName = "Qwen3-0.6B_dynamic_wi4b32_afp32.litertlm",
      url = "https://huggingface.co/litert-community/Qwen3-0.6B/resolve/main/Qwen3-0.6B_dynamic_wi4b32_afp32.litertlm",
      expectedBytes = 343_490_560L,
      sha256 = "bf1aba9ce8d963124407353c6aa4cbf72eba78db21ae133de983eac672ce83e0",
      minFreeBytes = 900_000_000L,
      maxContextTokens = 1280,
      repetitionPenalty = 1.12f,
      disableThinking = true,
    ),
    PACK_HYMT3_18B to LocalNmtPackSpec(
      id = PACK_HYMT3_18B,
      fileName = "Hy-MT3-1.8B_int8_gpu_composite_v0200.litertlm",
      url = "https://huggingface.co/litert-community/Hy-MT3-1.8B/resolve/main/Hy-MT3-1.8B_int8_gpu_composite_v0200.litertlm",
      expectedBytes = 1_828_622_336L,
      sha256 = "2ad0c8131cc54f07eb475d77fe28392ce97fb8c7e06388af7faf59e093a35fb4",
      minFreeBytes = 3_200_000_000L,
      maxContextTokens = 2048,
      repetitionPenalty = 1.05f,
      disableThinking = false,
    ),
  )

  private val downloadExecutor = Executors.newSingleThreadExecutor { runnable ->
    Thread(runnable, "rtmaga-local-nmt-dl").apply { isDaemon = true }
  }

  private val idleScheduler = Executors.newSingleThreadScheduledExecutor { runnable ->
    Thread(runnable, "rtmaga-local-nmt-idle").apply { isDaemon = true }
  }

  private val engineLock = Any()
  private var cachedEngine: Engine? = null
  private var cachedPackId: String? = null
  private var cachedBackendName: String? = null
  private val idleReleaseFuture = AtomicReference<ScheduledFuture<*>?>(null)
  private val inferenceInFlight = AtomicBoolean(false)
  private val activeConversation = AtomicReference<Conversation?>(null)
  private val cancelEpoch = AtomicLong(0L)
  private val activeJobGeneration = AtomicLong(0L)
  private val legacyCleaned = AtomicBoolean(false)

  private val stateLock = Any()
  private val activeDownloadPack = AtomicReference<String?>(null)
  private val downloadPhase = AtomicReference("idle")
  private val downloadedBytes = AtomicLong(0L)
  private val totalBytes = AtomicLong(0L)
  private val lastDownloadError = AtomicReference<String?>(null)
  private val cancelRequested = AtomicBoolean(false)

  private fun modelsDir(context: Context): File = File(context.filesDir, MODELS_SUBDIR)

  private fun cacheDir(context: Context): File = File(context.cacheDir, CACHE_SUBDIR)

  fun currentEpoch(): Long = cancelEpoch.get()

  fun isStale(expectedEpoch: Long): Boolean = cancelEpoch.get() != expectedEpoch

  fun cancelActiveTranslation() {
    cancelEpoch.incrementAndGet()
    runCatching { activeConversation.get()?.cancelProcess() }
  }

  fun releaseCachedEngineAsync() {
    val genAtRequest = activeJobGeneration.get()
    idleScheduler.execute {
      if (!inferenceInFlight.get() && activeJobGeneration.get() == genAtRequest) {
        closeCachedEngineIfGenerationMatches(genAtRequest)
      }
    }
  }

  fun releaseAll() {
    val genAtRelease = activeJobGeneration.get()
    cancelActiveTranslation()
    MlKitFastTranslator.releaseAll()
    closeCachedEngineIfGenerationMatches(genAtRelease)
  }

  private fun closeCachedEngineIfGenerationMatches(expectedGen: Long) {
    cancelIdleTimer()
    synchronized(engineLock) {
      if (activeJobGeneration.get() != expectedGen) {
        return
      }
      runCatching { cachedEngine?.close() }
      cachedEngine = null
      cachedPackId = null
      cachedBackendName = null
    }
  }

  private fun cancelIdleTimer() {
    idleReleaseFuture.getAndSet(null)?.cancel(false)
  }

  private fun scheduleIdleRelease(jobGen: Long) {
    cancelIdleTimer()
    val future = idleScheduler.schedule(
      {
        if (!inferenceInFlight.get() && activeJobGeneration.get() == jobGen) {
          closeCachedEngineIfGenerationMatches(jobGen)
        }
      },
      IDLE_RELEASE_MS,
      TimeUnit.MILLISECONDS,
    )
    idleReleaseFuture.set(future)
  }

  private fun cleanupLegacyFilesOnce(context: Context) {
    if (!legacyCleaned.compareAndSet(false, true)) return
    val dir = modelsDir(context)
    if (!dir.isDirectory) return
    val allowed = HashSet<String>(LITERT_PACK_SPECS.size * 2)
    for (spec in LITERT_PACK_SPECS.values) {
      allowed.add(spec.fileName)
      allowed.add("${spec.fileName}.tmp")
    }
    var prunedAny = false
    dir.listFiles()?.forEach { file ->
      if (file.isFile && !allowed.contains(file.name)) {
        if (runCatching { file.delete() }.getOrDefault(false)) {
          prunedAny = true
        }
      }
    }
    if (prunedAny) {
      runCatching { cacheDir(context).deleteRecursively() }
    }
  }

  fun normalizePackId(raw: String): String? {
    return when (raw.trim().lowercase(Locale.US)) {
      "mlkit_fast", "mlkit", "fast" -> PACK_MLKIT_FAST
      "qwen3_06b", "qwen3-0.6b", "0.6b", "qwen35_08b", "qwen3.5-0.8b", "0.8b", "08b" -> PACK_QWEN3_06B
      "hymt3_18b", "hy-mt3-1.8b", "hymt3", "1.8b", "qwen35_2b", "qwen3.5-2b", "2b", "qwen35_4b", "qwen3.5-4b", "4b" -> PACK_HYMT3_18B
      else -> null
    }
  }

  fun listDownloadedPacks(context: Context): List<String> {
    cleanupLegacyFilesOnce(context)
    val installed = mutableListOf<String>()
    if (MlKitFastTranslator.isPackReady()) {
      installed.add(PACK_MLKIT_FAST)
    }
    val dir = modelsDir(context)
    if (dir.isDirectory) {
      for ((id, spec) in LITERT_PACK_SPECS) {
        val f = File(dir, spec.fileName)
        if (f.isFile && f.length() == spec.expectedBytes) {
          installed.add(id)
        }
      }
    }
    return installed
  }

  fun isPackReady(context: Context, rawPackId: String): Boolean {
    val id = normalizePackId(rawPackId) ?: return false
    if (id == PACK_MLKIT_FAST) {
      return MlKitFastTranslator.isPackReady()
    }
    val spec = LITERT_PACK_SPECS[id] ?: return false
    val f = File(modelsDir(context), spec.fileName)
    return f.isFile && f.length() == spec.expectedBytes
  }

  fun deviceTotalRamMb(context: Context): Long {
    return runCatching {
      val am = context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
      val info = ActivityManager.MemoryInfo()
      am?.getMemoryInfo(info)
      info.totalMem / (1024L * 1024L)
    }.getOrDefault(0L)
  }

  fun availableStorageMb(context: Context): Long {
    return runCatching {
      StatFs(context.filesDir.absolutePath).availableBytes / (1024L * 1024L)
    }.getOrDefault(0L)
  }

  fun statusSnapshot(context: Context): LocalNmtStatusSnapshot {
    val packs = listDownloadedPacks(context)
    val active = activeDownloadPack.get()
    val dlBytes = downloadedBytes.get().coerceAtLeast(0L)
    val totBytes = totalBytes.get().coerceAtLeast(0L)
    val pct = when {
      active == null -> 0
      downloadPhase.get() == "verifying" -> 100
      totBytes > 0L -> ((dlBytes * 100L) / totBytes).toInt().coerceIn(0, 99)
      else -> 0
    }
    return LocalNmtStatusSnapshot(
      downloadedPacks = packs,
      downloadingPackId = active,
      phase = downloadPhase.get(),
      progressPercent = pct,
      downloadedBytes = dlBytes,
      totalBytes = totBytes,
      error = lastDownloadError.get(),
      deviceTotalRamMb = deviceTotalRamMb(context),
      availableStorageMb = availableStorageMb(context),
    )
  }

  private fun ensureNativeArm64Supported() {
    val primaryAbi = Build.SUPPORTED_ABIS.firstOrNull()?.lowercase(Locale.US) ?: ""
    if (primaryAbi.startsWith("x86")) {
      throw IllegalStateException(
        "LOCAL_NMT_UNSUPPORTED_ABI: LiteRT-LM requires a native ARM64 Android device"
      )
    }
    val cpuinfo = runCatching {
      File("/proc/cpuinfo").bufferedReader().use { reader ->
        val sb = StringBuilder()
        repeat(40) {
          val line = reader.readLine() ?: return@use sb.toString()
          sb.append(line).append('\n')
        }
        sb.toString()
      }
    }.getOrDefault("")
    if ((cpuinfo.contains("AuthenticAMD") || cpuinfo.contains("GenuineIntel")) &&
      !cpuinfo.contains("CPU implementer")
    ) {
      throw IllegalStateException(
        "LOCAL_NMT_UNSUPPORTED_ABI: LiteRT-LM requires a native ARM64 Android device"
      )
    }
  }

  fun cancelDownload(context: Context, rawPackId: String?): LocalNmtStatusSnapshot {
    val active = activeDownloadPack.get()
    if (active != null && (rawPackId.isNullOrBlank() || normalizePackId(rawPackId) == active)) {
      cancelRequested.set(true)
    }
    if (!rawPackId.isNullOrBlank()) {
      val id = normalizePackId(rawPackId)
      val spec = id?.let { LITERT_PACK_SPECS[it] }
      if (spec != null && active == null) {
        runCatching { File(modelsDir(context), "${spec.fileName}.tmp").delete() }
      }
    }
    return statusSnapshot(context)
  }

  fun deletePack(context: Context, rawPackId: String): LocalNmtStatusSnapshot {
    val id = normalizePackId(rawPackId)
      ?: throw IllegalArgumentException("UNSUPPORTED_LOCAL_NMT_PACK: $rawPackId")
    if (activeDownloadPack.get() == id) {
      cancelRequested.set(true)
    }
    cancelActiveTranslation()
    if (id == PACK_MLKIT_FAST) {
      MlKitFastTranslator.deleteAllModels()
    } else {
      val spec = LITERT_PACK_SPECS[id]
        ?: throw IllegalArgumentException("UNSUPPORTED_LOCAL_NMT_PACK: $rawPackId")
      synchronized(engineLock) {
        if (cachedPackId == id) {
          cancelIdleTimer()
          runCatching { cachedEngine?.close() }
          cachedEngine = null
          cachedPackId = null
          cachedBackendName = null
        }
        val dir = modelsDir(context)
        runCatching { File(dir, spec.fileName).delete() }
        if (activeDownloadPack.get() != id) {
          runCatching { File(dir, "${spec.fileName}.tmp").delete() }
        }
        runCatching { cacheDir(context).deleteRecursively() }
      }
    }
    if (activeDownloadPack.get() == null) {
      lastDownloadError.set(null)
      downloadPhase.set("idle")
      downloadedBytes.set(0L)
      totalBytes.set(0L)
    }
    return statusSnapshot(context)
  }

  fun startDownload(context: Context, rawPackId: String, wifiOnly: Boolean): LocalNmtStatusSnapshot {
    cleanupLegacyFilesOnce(context)
    val id = normalizePackId(rawPackId)
      ?: throw IllegalArgumentException("UNSUPPORTED_LOCAL_NMT_PACK: $rawPackId")
    if (isPackReady(context, id)) {
      lastDownloadError.set(null)
      downloadPhase.set("idle")
      return statusSnapshot(context)
    }

    if (id == PACK_MLKIT_FAST) {
      synchronized(stateLock) {
        val current = activeDownloadPack.get()
        if (current != null && current != id) {
          throw IllegalStateException("MODEL_DOWNLOAD_BUSY: already downloading $current")
        }
        if (current == id) {
          return statusSnapshot(context)
        }
        cancelRequested.set(false)
        lastDownloadError.set(null)
        activeDownloadPack.set(id)
        downloadPhase.set("downloading")
        downloadedBytes.set(0L)
        totalBytes.set(MlKitFastTranslator.TOTAL_PACK_BYTES)
      }
      val appCtx = context.applicationContext
      downloadExecutor.execute {
        try {
          MlKitFastTranslator.downloadAllModels(
            context = appCtx,
            wifiOnly = wifiOnly,
            cancelRequested = cancelRequested,
            onProgress = { dl, tot ->
              downloadedBytes.set(dl)
              totalBytes.set(tot)
            },
          )
          lastDownloadError.set(null)
          downloadPhase.set("idle")
          downloadedBytes.set(MlKitFastTranslator.TOTAL_PACK_BYTES)
        } catch (_: InterruptedException) {
          lastDownloadError.set(null)
          downloadPhase.set("idle")
          downloadedBytes.set(0L)
          totalBytes.set(0L)
        } catch (err: Exception) {
          lastDownloadError.set(err.message ?: "MODEL_DOWNLOAD_FAILED")
          downloadPhase.set("error")
        } finally {
          activeDownloadPack.set(null)
          cancelRequested.set(false)
        }
      }
      return statusSnapshot(context)
    }

    val spec = LITERT_PACK_SPECS[id]
      ?: throw IllegalArgumentException("UNSUPPORTED_LOCAL_NMT_PACK: $rawPackId")

    val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    val caps = cm?.activeNetwork?.let { cm.getNetworkCapabilities(it) }
    val hasInternet = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    if (!hasInternet) {
      throw IllegalStateException("MODEL_DOWNLOAD_OFFLINE: no active internet connection")
    }
    val isUnmetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    if (wifiOnly && !isUnmetered) {
      throw IllegalStateException(
        "MODEL_DOWNLOAD_WIFI_REQUIRED: current network is metered; switch to Any network or connect to Wi-Fi"
      )
    }

    val dir = modelsDir(context).apply { mkdirs() }
    val tmp = File(dir, "${spec.fileName}.tmp")
    val existingTmpBytes = if (tmp.isFile && tmp.length() <= spec.expectedBytes) tmp.length() else 0L
    val remainingBytes = (spec.expectedBytes - existingTmpBytes).coerceAtLeast(0L)
    val freeBytes = runCatching { StatFs(dir.absolutePath).availableBytes }.getOrDefault(0L)
    if (freeBytes < remainingBytes + MIN_HEADROOM_BYTES) {
      val needGb = String.format(Locale.US, "%.1f", spec.minFreeBytes.toDouble() / 1_000_000_000.0)
      throw IllegalStateException("INSUFFICIENT_STORAGE: need at least $needGb GB free storage")
    }

    synchronized(stateLock) {
      val current = activeDownloadPack.get()
      if (current != null && current != id) {
        throw IllegalStateException("MODEL_DOWNLOAD_BUSY: already downloading $current")
      }
      if (current == id) {
        return statusSnapshot(context)
      }
      cancelRequested.set(false)
      lastDownloadError.set(null)
      activeDownloadPack.set(id)
      downloadPhase.set("downloading")
      downloadedBytes.set(existingTmpBytes)
      totalBytes.set(spec.expectedBytes)
    }

    val appCtx = context.applicationContext
    downloadExecutor.execute {
      runDownloadWorker(appCtx, spec)
    }
    return statusSnapshot(context)
  }

  private fun openFollowingRedirects(initialUrl: String, resumeOffset: Long): HttpURLConnection {
    var currentUrl = initialUrl
    var redirects = 0
    while (redirects <= MAX_REDIRECTS) {
      val conn = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
        connectTimeout = 20_000
        readTimeout = 30_000
        instanceFollowRedirects = false
        requestMethod = "GET"
        setRequestProperty("User-Agent", "RtMaga-Android/1.0")
        if (resumeOffset > 0L) {
          setRequestProperty("Range", "bytes=$resumeOffset-")
        }
      }
      val code = conn.responseCode
      if (code in 301..308 && code != 304) {
        val location = conn.getHeaderField("Location")
        conn.disconnect()
        if (location.isNullOrBlank()) {
          throw IllegalStateException("MODEL_DOWNLOAD_FAILED: redirect without location")
        }
        currentUrl = URL(URL(currentUrl), location).toString()
        redirects++
        continue
      }
      return conn
    }
    throw IllegalStateException("MODEL_DOWNLOAD_FAILED: too many redirects")
  }

  private fun runDownloadWorker(context: Context, spec: LocalNmtPackSpec) {
    val dir = modelsDir(context).apply { mkdirs() }
    val target = File(dir, spec.fileName)
    val tmp = File(dir, "${spec.fileName}.tmp")
    val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
    val wakeLock = runCatching {
      pm?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "RtMaga:LocalNmtDownload")?.apply {
        acquire(20L * 60L * 1000L)
      }
    }.getOrNull()

    try {
      var resumeOffset = if (tmp.isFile && tmp.length() < spec.expectedBytes) tmp.length() else 0L
      if (tmp.isFile && tmp.length() > spec.expectedBytes) {
        tmp.delete()
        resumeOffset = 0L
      }
      downloadedBytes.set(resumeOffset)
      totalBytes.set(spec.expectedBytes)

      if (resumeOffset < spec.expectedBytes) {
        val conn = openFollowingRedirects(spec.url, resumeOffset)
        try {
          val code = conn.responseCode
          val appendMode = when (code) {
            HttpURLConnection.HTTP_PARTIAL -> resumeOffset > 0L
            HttpURLConnection.HTTP_OK -> {
              resumeOffset = 0L
              downloadedBytes.set(0L)
              false
            }
            else -> throw IllegalStateException("MODEL_DOWNLOAD_FAILED: HTTP $code")
          }
          BufferedInputStream(conn.inputStream, 64 * 1024).use { input ->
            FileOutputStream(tmp, appendMode).use { output ->
              val buf = ByteArray(64 * 1024)
              var written = resumeOffset
              while (true) {
                if (cancelRequested.get()) {
                  throw InterruptedException("CANCELLED")
                }
                val n = input.read(buf)
                if (n <= 0) break
                output.write(buf, 0, n)
                written += n
                downloadedBytes.set(written)
              }
              output.fd.sync()
            }
          }
        } finally {
          conn.disconnect()
        }
      }

      if (cancelRequested.get()) {
        throw InterruptedException("CANCELLED")
      }
      if (tmp.length() != spec.expectedBytes) {
        runCatching { tmp.delete() }
        throw IllegalStateException("MODEL_DOWNLOAD_INCOMPLETE: expected ${spec.expectedBytes} bytes, got ${tmp.length()}")
      }

      downloadPhase.set("verifying")
      val actualSha = computeSha256(tmp)
      if (!actualSha.equals(spec.sha256, ignoreCase = true)) {
        runCatching { tmp.delete() }
        throw IllegalStateException("MODEL_HASH_MISMATCH: verification failed for ${spec.id}")
      }

      if (target.exists()) {
        target.delete()
      }
      if (!tmp.renameTo(target)) {
        throw IllegalStateException("MODEL_INSTALL_FAILED: could not finalize ${spec.fileName}")
      }
      lastDownloadError.set(null)
      downloadPhase.set("idle")
      downloadedBytes.set(spec.expectedBytes)
    } catch (_: InterruptedException) {
      runCatching { tmp.delete() }
      lastDownloadError.set(null)
      downloadPhase.set("idle")
      downloadedBytes.set(0L)
      totalBytes.set(0L)
    } catch (err: Exception) {
      lastDownloadError.set(err.message ?: "MODEL_DOWNLOAD_FAILED")
      downloadPhase.set("error")
    } finally {
      activeDownloadPack.set(null)
      cancelRequested.set(false)
      runCatching {
        if (wakeLock?.isHeld == true) {
          wakeLock.release()
        }
      }
    }
  }

  private fun computeSha256(file: File): String {
    val digest = MessageDigest.getInstance("SHA-256")
    FileInputStream(file).use { fis ->
      val buf = ByteArray(256 * 1024)
      while (true) {
        if (cancelRequested.get()) {
          throw InterruptedException("CANCELLED")
        }
        val n = fis.read(buf)
        if (n <= 0) break
        digest.update(buf, 0, n)
      }
    }
    return digest.digest().joinToString("") { b -> String.format(Locale.US, "%02x", b) }
  }

  private fun optimalCpuThreads(): Int {
    val cores = Runtime.getRuntime().availableProcessors()
    return when {
      cores >= 8 -> 4
      cores >= 4 -> 4
      cores >= 2 -> cores
      else -> 2
    }
  }

  private fun getOrInitEngineLocked(context: Context, spec: LocalNmtPackSpec, modelFile: File): Engine {
    val existing = cachedEngine
    if (existing != null && cachedPackId == spec.id && existing.isInitialized()) {
      return existing
    }
    runCatching { existing?.close() }
    cachedEngine = null
    cachedPackId = null
    cachedBackendName = null

    val freeBytes = runCatching { StatFs(context.cacheDir.absolutePath).availableBytes }.getOrDefault(0L)
    val gpuCachePath = if (freeBytes >= GPU_CACHE_MIN_FREE_BYTES) {
      cacheDir(context).apply { mkdirs() }.absolutePath
    } else {
      ":nocache"
    }
    val cpuCachePath = if (freeBytes >= spec.expectedBytes) {
      cacheDir(context).apply { mkdirs() }.absolutePath
    } else {
      ":nocache"
    }

    val t0 = System.currentTimeMillis()
    var gpuEngine: Engine? = null
    try {
      gpuEngine = Engine(
        EngineConfig(
          modelPath = modelFile.absolutePath,
          backend = Backend.GPU(),
          maxNumTokens = spec.maxContextTokens,
          cacheDir = gpuCachePath,
        )
      )
      gpuEngine.initialize()
      cachedEngine = gpuEngine
      cachedPackId = spec.id
      cachedBackendName = "gpu"
      Log.i(TAG, "init ok pack=${spec.id} backend=gpu ms=${System.currentTimeMillis() - t0}")
      return gpuEngine
    } catch (gpuErr: Throwable) {
      runCatching { gpuEngine?.close() }
      if (gpuErr is OutOfMemoryError) {
        throw IllegalStateException("LOCAL_NMT_OOM: insufficient memory for ${spec.id}", gpuErr)
      }
      val detail = gpuErr.message?.replace(Regex("/[^\\s]+"), "<path>")?.take(120) ?: ""
      Log.w(TAG, "gpu init fallback to cpu pack=${spec.id} reason=${gpuErr.javaClass.simpleName} $detail")
    }

    val tCpu = System.currentTimeMillis()
    val cpuEngine = Engine(
      EngineConfig(
        modelPath = modelFile.absolutePath,
        backend = Backend.CPU(threadCount = optimalCpuThreads()),
        maxNumTokens = spec.maxContextTokens,
        cacheDir = cpuCachePath,
      )
    )
    try {
      cpuEngine.initialize()
      cachedEngine = cpuEngine
      cachedPackId = spec.id
      cachedBackendName = "cpu"
      Log.i(TAG, "init ok pack=${spec.id} backend=cpu ms=${System.currentTimeMillis() - tCpu}")
      return cpuEngine
    } catch (oom: OutOfMemoryError) {
      runCatching { cpuEngine.close() }
      throw IllegalStateException("LOCAL_NMT_OOM: insufficient memory for ${spec.id}", oom)
    } catch (err: Exception) {
      runCatching { cpuEngine.close() }
      throw err
    }
  }

  private fun isCancellationThrowable(err: Throwable): Boolean {
    var cur: Throwable? = err
    while (cur != null) {
      val msg = cur.message ?: ""
      if (msg.contains("CANCELLED", ignoreCase = true) || msg.contains("Task cancelled", ignoreCase = true)) {
        return true
      }
      cur = cur.cause
    }
    return false
  }

  fun translateBatch(
    context: Context,
    rawPackId: String,
    srcLang: String,
    dstLang: String,
    systemPrompt: String,
    userPayload: String,
    maxOutputTokens: Int,
    expectedEpoch: Long,
  ): String {
    runCatching { Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND) }
    if (isStale(expectedEpoch)) {
      throw IllegalStateException("CANCELLED")
    }
    val packId = normalizePackId(rawPackId) ?: PACK_MLKIT_FAST
    if (packId == PACK_MLKIT_FAST) {
      return MlKitFastTranslator.translateNumberedLines(
        srcLang = srcLang,
        dstLang = dstLang,
        numberedPayload = userPayload,
        isCancelled = { isStale(expectedEpoch) },
      )
    }

    ensureNativeArm64Supported()
    val spec = LITERT_PACK_SPECS[packId]
      ?: throw IllegalArgumentException("UNSUPPORTED_LOCAL_NMT_PACK: $packId")
    val modelFile = File(modelsDir(context), spec.fileName)
    if (!modelFile.isFile || modelFile.length() != spec.expectedBytes) {
      throw IllegalStateException("LOCAL_MODEL_NOT_DOWNLOADED: $packId")
    }
    val jobGen = activeJobGeneration.incrementAndGet()
    synchronized(engineLock) {
      if (isStale(expectedEpoch)) {
        throw IllegalStateException("CANCELLED")
      }
      cancelIdleTimer()
      inferenceInFlight.set(true)
      try {
        val engine = getOrInitEngineLocked(context, spec, modelFile)
        if (isStale(expectedEpoch)) {
          throw IllegalStateException("CANCELLED")
        }
        val outCap = maxOutputTokens.coerceIn(64, 512)
        val extraCtx = if (spec.disableThinking) {
          mapOf<String, Any>("enable_thinking" to false)
        } else {
          emptyMap()
        }
        val thinkingCfg = if (spec.disableThinking) {
          ThinkingConfig(enableThinking = false, thinkingTokenBudget = 0)
        } else {
          null
        }
        val repCfg = RepetitionPenaltyConfig(repetitionPenalty = spec.repetitionPenalty)
        val ngramCfg = NoRepeatNgramConfig(noRepeatNgramSize = 6, windowSize = 64)
        val sysInst = if (systemPrompt.isNotBlank()) Contents.of(systemPrompt) else null
        val convConfig = ConversationConfig(
          systemInstruction = sysInst,
          samplerConfig = SamplerConfig(topK = 1, topP = 1.0, temperature = 0.0),
          extraContext = extraCtx,
          maxOutputToken = outCap,
          thinkingConfig = thinkingCfg,
        )
        val tInfer = System.currentTimeMillis()
        val result = engine.createConversation(convConfig).use { conversation ->
          activeConversation.set(conversation)
          try {
            if (isStale(expectedEpoch)) {
              throw IllegalStateException("CANCELLED")
            }
            conversation.sendMessage(
              text = userPayload,
              extraContext = extraCtx,
              repetitionPenaltyConfig = repCfg,
              noRepeatNgramConfig = ngramCfg,
              maxOutputToken = outCap,
              thinkingConfig = thinkingCfg,
            ).toString()
          } finally {
            activeConversation.set(null)
          }
        }
        if (isStale(expectedEpoch)) {
          throw IllegalStateException("CANCELLED")
        }
        Log.i(
          TAG,
          "infer ok pack=${spec.id} backend=${cachedBackendName ?: "unknown"} ms=${System.currentTimeMillis() - tInfer} chars=${result.length}",
        )
        return result
      } catch (oom: OutOfMemoryError) {
        runCatching { cachedEngine?.close() }
        cachedEngine = null
        cachedPackId = null
        cachedBackendName = null
        throw IllegalStateException("LOCAL_NMT_OOM: insufficient memory for $packId", oom)
      } catch (err: Throwable) {
        if (isStale(expectedEpoch) || isCancellationThrowable(err)) {
          throw IllegalStateException("CANCELLED")
        }
        throw err
      } finally {
        inferenceInFlight.set(false)
        scheduleIdleRelease(jobGen)
      }
    }
  }
}
