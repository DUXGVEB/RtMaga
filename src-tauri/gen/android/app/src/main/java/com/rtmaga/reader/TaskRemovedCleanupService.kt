package com.rtmaga.reader

import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.IBinder
import java.io.File

class TaskRemovedCleanupService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    return START_NOT_STICKY
  }

  override fun onTaskRemoved(rootIntent: Intent?) {
    OffscreenWebViewPlugin.abortEngineTuneSessions()
    OffscreenWebViewPlugin.abortActiveSession(includeInteractive = true)
    StorageCleaner.purgeTransientPageCache(applicationContext)
    stopSelf()
    super.onTaskRemoved(rootIntent)
  }
}

object StorageCleaner {
  private fun purgeRoot(baseDir: File) {
    val pagesDir = File(baseDir, "cache/img/pages")
    if (pagesDir.exists()) {
      pagesDir.deleteRecursively()
      pagesDir.mkdirs()
    }
    val imgRoot = File(baseDir, "cache/img")
    if (imgRoot.isDirectory) {
      imgRoot.listFiles()?.forEach { child ->
        if (child.name != "covers" && child.name != "pages") {
          child.deleteRecursively()
        }
      }
    }
    for (tmpRel in arrayOf("cache/extract_tmp", "cache/tier3_tmp", "cache/engine_tune_tmp")) {
      val tmpDir = File(baseDir, tmpRel)
      if (tmpDir.exists()) {
        tmpDir.deleteRecursively()
      }
    }
    val offlineRoot = File(baseDir, "offline_manga")
    if (offlineRoot.isDirectory) {
      offlineRoot.listFiles()?.forEach { mangaDir ->
        if (mangaDir.isDirectory) {
          mangaDir.listFiles()?.forEach { child ->
            if (child.isDirectory) {
              child.deleteRecursively()
            }
          }
        }
      }
    }
  }

  fun purgeTransientPageCache(context: Context) {
    try {
      val roots = linkedSetOf<File>()
      context.dataDir?.let { roots.add(it) }
      context.filesDir?.let { roots.add(it) }
      for (root in roots) {
        purgeRoot(root)
      }
    } catch (_: Exception) {
    }
  }
}
