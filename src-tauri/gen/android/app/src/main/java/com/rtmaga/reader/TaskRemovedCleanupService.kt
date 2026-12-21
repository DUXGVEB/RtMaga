package com.rtmaga.reader

import android.content.Context
import java.io.File

object StorageCleaner {
  fun purgeTransientPageCache(context: Context) {
    try {
      val pagesDir = File(context.filesDir, "cache/img/pages")
      if (pagesDir.exists()) {
        pagesDir.deleteRecursively()
        pagesDir.mkdirs()
      }
      val imgRoot = File(context.filesDir, "cache/img")
      if (imgRoot.isDirectory) {
        imgRoot.listFiles()?.forEach { child ->
          if (child.name != "covers" && child.name != "pages") {
            child.deleteRecursively()
          }
        }
      }
    } catch (_: Exception) {
    }
  }
}
