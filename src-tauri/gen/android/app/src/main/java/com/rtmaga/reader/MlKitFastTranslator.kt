package com.rtmaga.reader

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.StatFs
import android.util.Log
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.common.model.DownloadConditions
import com.google.mlkit.common.model.RemoteModelManager
import com.google.mlkit.nl.translate.TranslateLanguage
import com.google.mlkit.nl.translate.TranslateRemoteModel
import com.google.mlkit.nl.translate.Translation
import com.google.mlkit.nl.translate.Translator
import com.google.mlkit.nl.translate.TranslatorOptions
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

internal object MlKitFastTranslator {
  private const val TAG = "MlKitFastTranslator"
  private const val BYTES_PER_LANG = 30_000_000L
  private const val MIN_FREE_BYTES = 450_000_000L
  private const val MAX_CACHED_TRANSLATORS = 4

  val ALL_LANG_CODES: List<String> = listOf(
    TranslateLanguage.ENGLISH,
    TranslateLanguage.VIETNAMESE,
    TranslateLanguage.JAPANESE,
    TranslateLanguage.KOREAN,
    TranslateLanguage.CHINESE,
    TranslateLanguage.THAI,
    TranslateLanguage.RUSSIAN,
    TranslateLanguage.FRENCH,
    TranslateLanguage.SPANISH,
    TranslateLanguage.GERMAN,
    TranslateLanguage.INDONESIAN,
  )

  val TOTAL_PACK_BYTES: Long = ALL_LANG_CODES.size * BYTES_PER_LANG

  private val translatorLock = Any()
  private val translators = LinkedHashMap<String, Translator>(4, 0.75f, true)
  private val verifiedPairs = ConcurrentHashMap.newKeySet<String>()

  fun mapLangCode(raw: String): String? {
    val clean = raw.trim().lowercase(Locale.US)
    return when {
      clean == "en" || clean.startsWith("en-") -> TranslateLanguage.ENGLISH
      clean == "vi" || clean.startsWith("vi-") -> TranslateLanguage.VIETNAMESE
      clean == "ja" || clean == "jp" || clean.startsWith("ja-") -> TranslateLanguage.JAPANESE
      clean == "ko" || clean == "kr" || clean.startsWith("ko-") -> TranslateLanguage.KOREAN
      clean == "zh" || clean.startsWith("zh-") -> TranslateLanguage.CHINESE
      clean == "th" || clean.startsWith("th-") -> TranslateLanguage.THAI
      clean == "ru" || clean.startsWith("ru-") -> TranslateLanguage.RUSSIAN
      clean == "fr" || clean.startsWith("fr-") -> TranslateLanguage.FRENCH
      clean == "es" || clean.startsWith("es-") -> TranslateLanguage.SPANISH
      clean == "de" || clean.startsWith("de-") -> TranslateLanguage.GERMAN
      clean == "id" || clean == "in" || clean.startsWith("id-") -> TranslateLanguage.INDONESIAN
      else -> null
    }
  }

  fun downloadedLangCodes(): Set<String> {
    return runCatching {
      val mgr = RemoteModelManager.getInstance()
      val models = Tasks.await(mgr.getDownloadedModels(TranslateRemoteModel::class.java), 5L, TimeUnit.SECONDS)
      models.map { it.language }.toSet()
    }.getOrDefault(emptySet())
  }

  fun isPackReady(): Boolean {
    val installed = downloadedLangCodes()
    return ALL_LANG_CODES.all { installed.contains(it) }
  }

  fun downloadAllModels(
    context: Context,
    wifiOnly: Boolean,
    cancelRequested: AtomicBoolean,
    onProgress: (downloadedBytes: Long, totalBytes: Long) -> Unit,
  ) {
    val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    val caps = cm?.activeNetwork?.let { cm.getNetworkCapabilities(it) }
    val hasInternet = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    if (!hasInternet) {
      throw IllegalStateException("MODEL_DOWNLOAD_OFFLINE: no active internet connection")
    }
    val isUnmetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    if (wifiOnly && !isUnmetered) {
      throw IllegalStateException("MODEL_DOWNLOAD_WIFI_REQUIRED: switch download network to Any network or connect to Wi-Fi")
    }
    val freeBytes = runCatching { StatFs(context.filesDir.absolutePath).availableBytes }.getOrDefault(0L)
    if (freeBytes < MIN_FREE_BYTES) {
      throw IllegalStateException("INSUFFICIENT_STORAGE: need at least 450 MB free storage")
    }

    val mgr = RemoteModelManager.getInstance()
    val installed = downloadedLangCodes()
    val conditions = DownloadConditions.Builder().apply {
      if (wifiOnly) requireWifi()
    }.build()

    var completed = 0L
    for (lang in ALL_LANG_CODES) {
      if (cancelRequested.get()) {
        throw InterruptedException("CANCELLED")
      }
      if (installed.contains(lang)) {
        completed++
        onProgress(completed * BYTES_PER_LANG, TOTAL_PACK_BYTES)
        continue
      }
      val model = TranslateRemoteModel.Builder(lang).build()
      Tasks.await(mgr.download(model, conditions), 90L, TimeUnit.SECONDS)
      if (cancelRequested.get()) {
        throw InterruptedException("CANCELLED")
      }
      completed++
      onProgress(completed * BYTES_PER_LANG, TOTAL_PACK_BYTES)
    }
    verifiedPairs.clear()
    Log.i(TAG, "download ok langs=${ALL_LANG_CODES.size}")
  }

  fun deleteAllModels() {
    releaseAll()
    val mgr = RemoteModelManager.getInstance()
    for (lang in ALL_LANG_CODES) {
      runCatching {
        val model = TranslateRemoteModel.Builder(lang).build()
        Tasks.await(mgr.deleteDownloadedModel(model), 15L, TimeUnit.SECONDS)
      }
    }
    verifiedPairs.clear()
  }

  fun releaseAll() {
    synchronized(translatorLock) {
      translators.values.forEach { t -> runCatching { t.close() } }
      translators.clear()
    }
  }

  private fun getOrCreateTranslator(src: String, dst: String): Translator {
    val key = "$src->$dst"
    synchronized(translatorLock) {
      translators[key]?.let { return it }
      if (translators.size >= MAX_CACHED_TRANSLATORS) {
        val oldestKey = translators.entries.firstOrNull()?.key
        if (oldestKey != null) {
          runCatching { translators.remove(oldestKey)?.close() }
        }
      }
      val opts = TranslatorOptions.Builder()
        .setSourceLanguage(src)
        .setTargetLanguage(dst)
        .build()
      val created = Translation.getClient(opts)
      translators[key] = created
      return created
    }
  }

  fun translateNumberedLines(
    srcLang: String,
    dstLang: String,
    numberedPayload: String,
    isCancelled: () -> Boolean,
  ): String {
    if (isCancelled()) {
      throw IllegalStateException("CANCELLED")
    }
    val src = mapLangCode(srcLang) ?: TranslateLanguage.ENGLISH
    val dst = mapLangCode(dstLang) ?: TranslateLanguage.VIETNAMESE
    if (src == dst) {
      return numberedPayload
    }

    val items = ArrayList<Pair<String, String>>()
    for (rawLine in numberedPayload.lineSequence()) {
      val trimmed = rawLine.trim()
      if (trimmed.isEmpty()) continue
      val sep = trimmed.indexOf('|')
      if (sep <= 0) continue
      val idx = trimmed.substring(0, sep).trim()
      val text = trimmed.substring(sep + 1).trim()
      if (idx.isNotEmpty() && text.isNotEmpty()) {
        items.add(idx to text)
      }
    }
    if (items.isEmpty()) {
      return ""
    }

    val t0 = System.currentTimeMillis()
    val translator = getOrCreateTranslator(src, dst)
    val pairKey = "$src->$dst"
    if (!verifiedPairs.contains(pairKey)) {
      val installed = downloadedLangCodes()
      if (!installed.contains(src) || !installed.contains(dst)) {
        throw IllegalStateException("LOCAL_MODEL_NOT_DOWNLOADED: mlkit_fast")
      }
      Tasks.await(translator.downloadModelIfNeeded(), 30L, TimeUnit.SECONDS)
      verifiedPairs.add(pairKey)
    }

    if (isCancelled()) {
      throw IllegalStateException("CANCELLED")
    }

    val tasks = items.map { (_, text) -> translator.translate(text) }
    Tasks.await(Tasks.whenAllComplete(tasks), 20L, TimeUnit.SECONDS)

    if (isCancelled()) {
      throw IllegalStateException("CANCELLED")
    }

    val out = StringBuilder(numberedPayload.length + 64)
    for (i in items.indices) {
      val (idx, orig) = items[i]
      val translated = if (tasks[i].isSuccessful) {
        (tasks[i].result ?: orig).replace('\r', ' ').replace('\n', ' ').trim().ifEmpty { orig }
      } else {
        orig
      }
      if (out.isNotEmpty()) out.append('\n')
      out.append(idx).append('|').append(translated)
    }
    Log.i(TAG, "infer ok pair=$pairKey lines=${items.size} ms=${System.currentTimeMillis() - t0}")
    return out.toString()
  }
}
