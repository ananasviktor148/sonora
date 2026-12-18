package com.sonora.hiresplayer

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL

data class AndroidReleaseInfo(
  val version: String,
  val tagName: String,
  val title: String,
  val notes: String,
  val htmlUrl: String,
  val publishedDate: String,
  val assetName: String?,
  val downloadUrl: String?,
  val assetSize: Long?,
)

sealed class AndroidUpdateState {
  data object Idle : AndroidUpdateState()
  data object Checking : AndroidUpdateState()
  data class UpToDate(val latestVersion: String, val checkedAtSecs: Long) : AndroidUpdateState()
  data class Available(val release: AndroidReleaseInfo) : AndroidUpdateState()
  data class Downloading(
    val release: AndroidReleaseInfo,
    val downloaded: Long,
    val total: Long?,
  ) : AndroidUpdateState()

  data class ReadyToInstall(
    val release: AndroidReleaseInfo,
    val apkFile: File,
  ) : AndroidUpdateState()

  data class Error(val message: String) : AndroidUpdateState()

  val isBusy: Boolean
    get() = this is Checking || this is Downloading

  val releaseOrNull: AndroidReleaseInfo?
    get() = when (this) {
      is Available -> release
      is Downloading -> release
      is ReadyToInstall -> release
      else -> null
    }
}

data class UpdatePrefsUi(
  val autoCheckEnabled: Boolean = true,
  val autoDownloadApk: Boolean = false,
  val skippedVersion: String? = null,
  val lastCheckedSecs: Long = 0L,
)

data class PatchNotesDialogData(
  val version: String,
  val title: String,
  val notes: String,
)

object SonoraUpdater {
  const val GITHUB_REPO = "ananasviktor148/sonora"
  const val GITHUB_RELEASES_API = "https://api.github.com/repos/ananasviktor148/sonora/releases/latest"
  const val GITHUB_RELEASES_PAGE = "https://github.com/ananasviktor148/sonora/releases"
  const val AUTO_CHECK_INTERVAL_SECS = 6L * 3600L

  const val CURRENT_RELEASE_TITLE = "Sonora v1.2.2 — Folder Playlist Import, Atelier R1 & Auto-Update"
  const val CURRENT_RELEASE_NOTES = """## Highlights
- **Select Folder on Playlist Creation**: Tap `+ NEW` → `SELECT FOLDER` (or `+ FOLDER`) to import an entire music folder into a playlist in one tap, with automatic playlist naming, zero-copy direct storage playback, and `.m3u8` track ordering.
- **Built-In Android Auto-Updater**: Checks GitHub Releases, downloads signed ARM64 APKs with live progress, launches Android's package installer in one tap, and opens What's New patch notes after updating.
- **Atelier R1 Android Redesign**: Smooth Ink Curve 2048-pt FFT analyzer, 3-row IN/DSP/OUT studio patchbay, circular vermilion Variant D transport dial, dynamic Light/Dark system bars, and one-tap Quick Audio Profiles.
- **64-Bit Multi-Channel Upmixer (4.0 / 5.1 / 7.1)**: Real-time stereo-to-surround expansion with Mid/Side center extraction, 24 dB/oct Linkwitz-Riley LFE crossover, Haas surround delay lines, and live 4/6/8-channel VU meters & Mute/Solo.
- **Play Next & Up Next Queue**: Tap `NEXT` on any track row (or use the row menu) to queue tracks to play next, with a live `UP NEXT` drawer in Playlists.

## Peace EQ & Engine
- **Peace EQ Controls**: Added Prevent Clipping (`NO-CLIP`), L/R Balance, Swap L/R, and Mono Sum controls.
- **Frame-Aligned Multi-Channel Engine**: Clean whole-frame metering and surround routing across all channel layouts."""

  private const val PREFS_NAME = "sonora_updater_prefs"
  private const val KEY_AUTO_CHECK = "auto_check_enabled"
  private const val KEY_AUTO_DOWNLOAD = "auto_download_apk"
  private const val KEY_SKIPPED_VER = "skipped_version"
  private const val KEY_LAST_CHECKED = "last_checked_secs"
  private const val KEY_LAST_SEEN_VER = "last_seen_version"
  private const val KEY_PENDING_VER = "pending_notes_ver"
  private const val KEY_PENDING_TITLE = "pending_notes_title"
  private const val KEY_PENDING_BODY = "pending_notes_body"

  fun installedVersion(context: Context): String {
    return try {
      val info = context.packageManager.getPackageInfo(context.packageName, 0)
      info.versionName?.trim().takeUnless { it.isNullOrEmpty() } ?: "1.2.1"
    } catch (_: Exception) {
      "1.2.1"
    }
  }

  fun loadPrefs(context: Context): UpdatePrefsUi {
    val p = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    return UpdatePrefsUi(
      autoCheckEnabled = p.getBoolean(KEY_AUTO_CHECK, true),
      autoDownloadApk = p.getBoolean(KEY_AUTO_DOWNLOAD, false),
      skippedVersion = p.getString(KEY_SKIPPED_VER, null),
      lastCheckedSecs = p.getLong(KEY_LAST_CHECKED, 0L),
    )
  }

  fun savePrefs(context: Context, prefs: UpdatePrefsUi) {
    context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE).edit()
      .putBoolean(KEY_AUTO_CHECK, prefs.autoCheckEnabled)
      .putBoolean(KEY_AUTO_DOWNLOAD, prefs.autoDownloadApk)
      .putString(KEY_SKIPPED_VER, prefs.skippedVersion)
      .putLong(KEY_LAST_CHECKED, prefs.lastCheckedSecs)
      .apply()
  }

  fun markCheckedNow(context: Context): Long {
    val now = System.currentTimeMillis() / 1000L
    context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE).edit()
      .putLong(KEY_LAST_CHECKED, now)
      .apply()
    return now
  }

  fun shouldAutoCheck(prefs: UpdatePrefsUi): Boolean {
    if (!prefs.autoCheckEnabled) return false
    val now = System.currentTimeMillis() / 1000L
    return (now - prefs.lastCheckedSecs) >= AUTO_CHECK_INTERVAL_SECS
  }

  /**
   * Returns PatchNotesDialogData once after an upgrade; silently records version on first install.
   */
  fun checkPostUpdatePatchNotes(context: Context): PatchNotesDialogData? {
    val current = installedVersion(context)
    val p = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    val lastSeen = p.getString(KEY_LAST_SEEN_VER, null)
    if (lastSeen == current) return null

    // Detect whether user upgraded from an older Sonora install (existing config.json in filesDir)
    val existingInstall = File(context.filesDir, "config.json").exists() || lastSeen != null
    val pendingVer = p.getString(KEY_PENDING_VER, null)
    val pendingTitle = p.getString(KEY_PENDING_TITLE, null)
    val pendingBody = p.getString(KEY_PENDING_BODY, null)

    p.edit()
      .putString(KEY_LAST_SEEN_VER, current)
      .remove(KEY_PENDING_VER)
      .remove(KEY_PENDING_TITLE)
      .remove(KEY_PENDING_BODY)
      .apply()

    if (!existingInstall) return null

    val title = if (pendingVer == current && !pendingTitle.isNullOrBlank()) {
      pendingTitle
    } else {
      CURRENT_RELEASE_TITLE
    }
    val notes = if (pendingVer == current && !pendingBody.isNullOrBlank()) {
      pendingBody
    } else {
      CURRENT_RELEASE_NOTES
    }
    return PatchNotesDialogData(version = current, title = title, notes = notes)
  }

  fun isTrustedGitHubUrl(url: String): Boolean {
    if (!url.startsWith("https://")) return false
    val host = url.removePrefix("https://").substringBefore('/').substringBefore('?').lowercase()
    return host == "github.com" ||
      host == "api.github.com" ||
      host == "objects.githubusercontent.com" ||
      host == "release-assets.githubusercontent.com" ||
      host == "github-releases.githubusercontent.com"
  }

  fun isNewerVersion(current: String, candidate: String): Boolean {
    val a = parseSemVer(current) ?: return false
    val b = parseSemVer(candidate) ?: return false
    for (i in 0 until 3) {
      if (b[i] != a[i]) return b[i] > a[i]
    }
    return false
  }

  private fun parseSemVer(raw: String): IntArray? {
    val clean = raw.trim().trimStart('v', 'V').substringBefore('+').substringBefore('-')
    if (clean.isEmpty()) return null
    val parts = clean.split('.')
    if (parts.size > 3) return null
    return try {
      intArrayOf(
        parts[0].toInt(),
        parts.getOrElse(1) { "0" }.toInt(),
        parts.getOrElse(2) { "0" }.toInt(),
      )
    } catch (_: NumberFormatException) {
      null
    }
  }

  fun fetchLatestRelease(): AndroidReleaseInfo {
    val conn = (URL(GITHUB_RELEASES_API).openConnection() as HttpURLConnection).apply {
      requestMethod = "GET"
      connectTimeout = 10_000
      readTimeout = 15_000
      setRequestProperty("Accept", "application/vnd.github+json")
      setRequestProperty("User-Agent", "Sonora-Android-Updater")
    }
    try {
      val code = conn.responseCode
      if (code !in 200..299) {
        throw IllegalStateException("GitHub API returned HTTP $code")
      }
      val body = conn.inputStream.bufferedReader().use { it.readText() }
      val root = JSONObject(body)
      if (root.optBoolean("draft", false) || root.optBoolean("prerelease", false)) {
        throw IllegalStateException("Latest release is draft or prerelease")
      }
      val tag = root.optString("tag_name").trim()
      val cleanVer = tag.trimStart('v', 'V')
      if (parseSemVer(cleanVer) == null) {
        throw IllegalStateException("Unrecognized release tag '$tag'")
      }
      val title = root.optString("name").trim().ifEmpty { "Sonora $tag" }
      val notes = root.optString("body").replace("\r\n", "\n").trim()
      val htmlUrl = root.optString("html_url").takeIf { isTrustedGitHubUrl(it) } ?: GITHUB_RELEASES_PAGE
      val publishedDate = root.optString("published_at").take(10)

      val assets = root.optJSONArray("assets")
      var bestName: String? = null
      var bestUrl: String? = null
      var bestSize: Long? = null
      if (assets != null) {
        // Prefer arm64 .apk, then any .apk
        var fallbackName: String? = null
        var fallbackUrl: String? = null
        var fallbackSize: Long? = null
        for (i in 0 until assets.length()) {
          val a = assets.optJSONObject(i) ?: continue
          val name = a.optString("name")
          val dl = a.optString("browser_download_url")
          val sz = a.optLong("size", 0L).takeIf { it > 0L }
          if (!name.lowercase().endsWith(".apk") || !isTrustedGitHubUrl(dl)) continue
          if (name.lowercase().contains("arm64")) {
            bestName = name
            bestUrl = dl
            bestSize = sz
            break
          } else if (fallbackName == null) {
            fallbackName = name
            fallbackUrl = dl
            fallbackSize = sz
          }
        }
        if (bestUrl == null) {
          bestName = fallbackName
          bestUrl = fallbackUrl
          bestSize = fallbackSize
        }
      }

      return AndroidReleaseInfo(
        version = cleanVer,
        tagName = tag,
        title = title,
        notes = notes,
        htmlUrl = htmlUrl,
        publishedDate = publishedDate,
        assetName = bestName,
        downloadUrl = bestUrl,
        assetSize = bestSize,
      )
    } finally {
      conn.disconnect()
    }
  }

  fun stagedApkFile(context: Context, release: AndroidReleaseInfo): File? {
    val name = release.assetName ?: return null
    val safeName = name.replace(Regex("[^A-Za-z0-9._-]"), "_")
    val dir = File(context.cacheDir, "updates").apply { mkdirs() }
    val f = File(dir, safeName)
    if (!f.exists()) return null
    val sizeOk = release.assetSize?.let { f.length() == it } ?: (f.length() > 65_536L)
    return if (sizeOk && hasZipMagic(f)) f else null
  }

  fun downloadApk(
    context: Context,
    release: AndroidReleaseInfo,
    onProgress: (downloaded: Long, total: Long?) -> Unit,
  ): File {
    val dlUrl = release.downloadUrl ?: throw IllegalStateException("No Android APK attached to release")
    if (!isTrustedGitHubUrl(dlUrl)) {
      throw IllegalStateException("Untrusted download URL")
    }
    val safeName = (release.assetName ?: "Sonora-${release.version}-arm64.apk")
      .replace(Regex("[^A-Za-z0-9._-]"), "_")
    val dir = File(context.cacheDir, "updates").apply { mkdirs() }
    val tmpFile = File(dir, "$safeName.part")
    val finalFile = File(dir, safeName)

    var currentUrl = dlUrl
    var redirects = 0
    lateinit var conn: HttpURLConnection
    while (true) {
      if (!isTrustedGitHubUrl(currentUrl)) {
        throw IllegalStateException("Redirected to untrusted host")
      }
      conn = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
        instanceFollowRedirects = false
        connectTimeout = 15_000
        readTimeout = 30_000
        setRequestProperty("User-Agent", "Sonora-Android-Updater")
      }
      val code = conn.responseCode
      if (code in 301..308) {
        val loc = conn.getHeaderField("Location") ?: throw IllegalStateException("Empty redirect")
        conn.disconnect()
        if (++redirects > 6) throw IllegalStateException("Too many redirects")
        currentUrl = loc
        continue
      }
      if (code !in 200..299) {
        conn.disconnect()
        throw IllegalStateException("Download failed (HTTP $code)")
      }
      break
    }

    try {
      val total = conn.contentLengthLong.takeIf { it > 0L } ?: release.assetSize
      var downloaded = 0L
      var lastEmit = 0L
      val buf = ByteArray(32_768)
      conn.inputStream.use { input ->
        FileOutputStream(tmpFile).use { output ->
          while (true) {
            val n = input.read(buf)
            if (n <= 0) break
            output.write(buf, 0, n)
            downloaded += n
            val now = System.currentTimeMillis()
            if (now - lastEmit >= 100L) {
              lastEmit = now
              onProgress(downloaded, total)
            }
          }
        }
      }
      onProgress(downloaded, total)

      if (!hasZipMagic(tmpFile)) {
        tmpFile.delete()
        throw IllegalStateException("Downloaded APK is corrupted or invalid")
      }
      if (finalFile.exists()) finalFile.delete()
      if (!tmpFile.renameTo(finalFile)) {
        tmpFile.copyTo(finalFile, overwrite = true)
        tmpFile.delete()
      }
      return finalFile
    } finally {
      conn.disconnect()
    }
  }

  /**
   * Launches Android's system package installer for the downloaded APK.
   * Returns null on success, or a user-facing guidance message if unknown-apps permission is needed.
   */
  fun launchApkInstaller(context: Context, apkFile: File, release: AndroidReleaseInfo): String? {
    // Persist release notes so the newly upgraded app displays What's New automatically
    if (release.notes.isNotBlank()) {
      context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE).edit()
        .putString(KEY_PENDING_VER, release.version)
        .putString(KEY_PENDING_TITLE, release.title)
        .putString(KEY_PENDING_BODY, release.notes)
        .apply()
    }

    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
      !context.packageManager.canRequestPackageInstalls()
    ) {
      val permIntent = Intent(
        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
        Uri.parse("package:${context.packageName}"),
      ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      context.startActivity(permIntent)
      return "ALLOW 'INSTALL UNKNOWN APPS' FOR SONORA, THEN TAP INSTALL AGAIN"
    }

    val uri = FileProvider.getUriForFile(
      context,
      "${context.packageName}.fileprovider",
      apkFile,
    )
    val intent = Intent(Intent.ACTION_VIEW).apply {
      setDataAndType(uri, "application/vnd.android.package-archive")
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    context.startActivity(intent)
    return null
  }

  fun openUrl(context: Context, url: String) {
    try {
      val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url))
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      context.startActivity(intent)
    } catch (_: Exception) {
    }
  }

  fun formatBytes(bytes: Long): String = when {
    bytes >= 1_048_576L -> String.format("%.1f MB", bytes / 1_048_576.0)
    bytes >= 1_024L -> String.format("%.0f KB", bytes / 1_024.0)
    else -> "$bytes B"
  }

  private fun hasZipMagic(file: File): Boolean {
    return try {
      file.inputStream().use { inp ->
        val header = ByteArray(4)
        inp.read(header) == 4 &&
          header[0] == 0x50.toByte() &&
          header[1] == 0x4B.toByte() &&
          header[2] == 0x03.toByte() &&
          header[3] == 0x04.toByte()
      }
    } catch (_: Exception) {
      false
    }
  }
}
