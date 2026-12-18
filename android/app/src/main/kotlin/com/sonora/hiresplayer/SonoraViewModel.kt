package com.sonora.hiresplayer

import android.app.Application
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.security.MessageDigest

class SonoraViewModel(application: Application) : AndroidViewModel(application) {

  private val appContext = application.applicationContext

  private val _state = MutableStateFlow(SonoraState())
  val state: StateFlow<SonoraState> = _state.asStateFlow()

  private val _visualizer = MutableStateFlow(FloatArray(120))
  val visualizer: StateFlow<FloatArray> = _visualizer.asStateFlow()

  private val _coverBitmap = MutableStateFlow<ImageBitmap?>(null)
  val coverBitmap: StateFlow<ImageBitmap?> = _coverBitmap.asStateFlow()

  private val _toastMessage = MutableStateFlow<String?>(null)
  val toastMessage: StateFlow<String?> = _toastMessage.asStateFlow()

  private val _fetchingLyrics = MutableStateFlow(false)
  val fetchingLyrics: StateFlow<Boolean> = _fetchingLyrics.asStateFlow()

  private val _plugins = MutableStateFlow(PluginsSnapshotUi())
  val plugins: StateFlow<PluginsSnapshotUi> = _plugins.asStateFlow()

  private val _updateState = MutableStateFlow<AndroidUpdateState>(AndroidUpdateState.Idle)
  val updateState: StateFlow<AndroidUpdateState> = _updateState.asStateFlow()

  private val _updatePrefs = MutableStateFlow(SonoraUpdater.loadPrefs(appContext))
  val updatePrefs: StateFlow<UpdatePrefsUi> = _updatePrefs.asStateFlow()

  private val _patchNotes = MutableStateFlow<PatchNotesDialogData?>(null)
  val patchNotes: StateFlow<PatchNotesDialogData?> = _patchNotes.asStateFlow()

  val installedVersion: String = SonoraUpdater.installedVersion(appContext)

  private var lastCoverRevision: Long = -1L

  init {
    SonoraNative.nativeInit(appContext.filesDir.absolutePath)
    SonoraPlaybackService.sendAction(appContext, SonoraPlaybackService.ACTION_START)
    refreshNow()
    startPollingLoops()
    _patchNotes.value = SonoraUpdater.checkPostUpdatePatchNotes(appContext)
    if (SonoraUpdater.shouldAutoCheck(_updatePrefs.value)) {
      viewModelScope.launch(Dispatchers.IO) {
        delay(2500L)
        checkForUpdatesInternal(manual = false)
      }
    }
  }

  private fun startPollingLoops() {
    // State snapshot loop (~5 Hz playing, ~2 Hz idle)
    viewModelScope.launch(Dispatchers.Default) {
      refreshPluginsInternal()
      while (true) {
        refreshSnapshotInternal()
        delay(if (_state.value.isPlaying) 180L else 450L)
      }
    }
    // Visualizer loop (~30 fps playing, slow decay idle)
    viewModelScope.launch(Dispatchers.Default) {
      while (true) {
        val floats = SonoraNative.nativeGetVisualizerFloats()
        if (floats.size >= 120) {
          _visualizer.value = floats
        }
        val active = _state.value.isPlaying || floats.any { it > 0.005f }
        delay(if (active) 33L else 180L)
      }
    }
  }

  fun showToast(msg: String) {
    _toastMessage.value = msg
    viewModelScope.launch {
      delay(3200L)
      if (_toastMessage.value == msg) _toastMessage.value = null
    }
  }

  fun refreshNow() {
    viewModelScope.launch(Dispatchers.Default) {
      refreshSnapshotInternal()
      refreshPluginsInternal()
    }
  }

  private fun refreshPluginsInternal() {
    _plugins.value = SonoraPluginsJsonParser.parse(SonoraNative.nativeGetPluginsJson())
  }

  private fun refreshSnapshotInternal() {
    val snap = SonoraJsonParser.parseSnapshot(SonoraNative.nativeGetStateJson())
    _state.value = snap
    snap.toast?.let { showToast(it) }
    if (snap.coverRevision != lastCoverRevision) {
      lastCoverRevision = snap.coverRevision
      val raw = SonoraNative.nativeGetCoverArtBytes()
      _coverBitmap.value = if (raw.isNotEmpty()) {
        BitmapFactory.decodeByteArray(raw, 0, raw.size)?.asImageBitmap()
      } else null
    }
  }

  private fun runEngineAction(refreshService: Boolean = false, block: () -> Unit) {
    viewModelScope.launch(Dispatchers.Default) {
      block()
      refreshSnapshotInternal()
      if (refreshService) {
        SonoraPlaybackService.sendAction(appContext, SonoraPlaybackService.ACTION_REFRESH)
      }
    }
  }

  // ── Transport & Playback ───────────────────────────────────────────────────

  fun togglePlayPause() = runEngineAction(refreshService = true) { SonoraNative.nativeTogglePlayPause() }
  fun stop() = runEngineAction(refreshService = true) { SonoraNative.nativeStop() }
  fun nextTrack() = runEngineAction(refreshService = true) { SonoraNative.nativeNext(true) }
  fun prevTrack() = runEngineAction(refreshService = true) { SonoraNative.nativePrev() }
  fun seekTo(seconds: Double) = runEngineAction(refreshService = true) { SonoraNative.nativeSeek(seconds) }
  fun loadTrack(playlistId: String, index: Int, autoplay: Boolean = true) =
    runEngineAction(refreshService = true) { SonoraNative.nativeLoadTrack(playlistId, index, autoplay) }
  fun queuePlayNext(playlistId: String, index: Int) =
    runEngineAction { SonoraNative.nativeQueuePlayNext(playlistId, index) }
  fun queueAddUpNext(playlistId: String, index: Int) =
    runEngineAction { SonoraNative.nativeQueueAddUpNext(playlistId, index) }
  fun playUpNextAt(pos: Int) =
    runEngineAction(refreshService = true) { SonoraNative.nativePlayUpNextAt(pos) }
  fun removeUpNext(pos: Int) =
    runEngineAction { SonoraNative.nativeRemoveUpNext(pos) }
  fun clearUpNext() =
    runEngineAction { SonoraNative.nativeClearUpNext() }

  fun setVolume(vol: Float) = runEngineAction { SonoraNative.nativeSetVolume(vol) }
  fun toggleMute() = runEngineAction { SonoraNative.nativeSetMuted(!_state.value.muted) }
  fun toggleShuffle() = runEngineAction { SonoraNative.nativeToggleShuffle() }
  fun cycleRepeat() = runEngineAction { SonoraNative.nativeCycleRepeat() }

  // ── DSP / Upsampler / DSD / Multi-Channel / EQ / AudioGate Auto Volume ────

  fun updateConfig(transform: (ConfigUi) -> ConfigUi) {
    val updated = transform(_state.value.config)
    runEngineAction(refreshService = true) {
      SonoraNative.nativeUpdateConfigJson(updated.toRustJson())
    }
  }

  fun cycleAutoVolume() = runEngineAction { SonoraNative.nativeCycleAutoVolume() }
  fun reanalyzeAutoVolume() = runEngineAction { SonoraNative.nativeReanalyzeAutoVolume() }

  fun toggleChannelMute(ch: Int) {
    val s = _state.value
    val curM = s.channelMuted.getOrElse(ch) { false }
    val curS = s.channelSolo.getOrElse(ch) { false }
    runEngineAction { SonoraNative.nativeSetChannelMuteSolo(ch, !curM, curS) }
  }

  fun toggleChannelSolo(ch: Int) {
    val s = _state.value
    val curM = s.channelMuted.getOrElse(ch) { false }
    val curS = s.channelSolo.getOrElse(ch) { false }
    runEngineAction { SonoraNative.nativeSetChannelMuteSolo(ch, curM, !curS) }
  }

  fun resetMuteSolo() = runEngineAction { SonoraNative.nativeResetMuteSolo() }

  // ── Playlists ──────────────────────────────────────────────────────────────

  fun createPlaylist(name: String, copyCurrent: Boolean, seedIndex: Int = -1) =
    runEngineAction { SonoraNative.nativeCreatePlaylist(name, copyCurrent, seedIndex) }

  fun switchPlaylist(id: String) = runEngineAction { SonoraNative.nativeSwitchPlaylist(id) }
  fun renamePlaylist(id: String, newName: String) = runEngineAction { SonoraNative.nativeRenamePlaylist(id, newName) }
  fun duplicatePlaylist(id: String) = runEngineAction { SonoraNative.nativeDuplicatePlaylist(id) }
  fun deletePlaylist(id: String) = runEngineAction { SonoraNative.nativeDeletePlaylist(id) }
  fun addTrackToPlaylist(targetId: String, sourceIndex: Int) =
    runEngineAction { SonoraNative.nativeAddTrackToPlaylist(targetId, sourceIndex) }
  fun removeTrack(index: Int) = runEngineAction { SonoraNative.nativeRemoveTrack(index) }
  fun moveTrack(from: Int, to: Int) = runEngineAction { SonoraNative.nativeMoveTrack(from, to) }
  fun clearActivePlaylist() = runEngineAction(refreshService = true) { SonoraNative.nativeClearActivePlaylist() }
  fun restoreStudioReferences() = runEngineAction(refreshService = true) { SonoraNative.nativeRestoreStudioReferences() }

  // ── SAF File Import (Audio / Playlists / Lyrics) ───────────────────────────

  fun importAudioFolder(treeUri: Uri, newPlaylistName: String? = null) {
    viewModelScope.launch(Dispatchers.IO) {
      val folderLabel = resolveTreeFolderName(treeUri)
      showToast("SCANNING FOLDER · ${folderLabel.uppercase()}…")

      if (!newPlaylistName.isNullOrBlank()) {
        SonoraNative.nativeCreatePlaylist(newPlaylistName.trim(), false, -1)
        refreshSnapshotInternal()
      }

      val audioExts = setOf(
        "flac", "wav", "dsf", "dff", "alac", "m4a", "mp3", "ogg",
        "opus", "aiff", "aif", "caf", "wv", "ape", "aac", "wma", "mka",
      )

      val foundDocs = mutableListOf<Triple<String, Uri, String>>() // (docId, docUri, displayName)
      var m3uOrder: List<String>? = null

      fun scanDir(parentDocId: String, depth: Int) {
        if (depth > 6) return
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId)
        val projection = arrayOf(
          DocumentsContract.Document.COLUMN_DOCUMENT_ID,
          DocumentsContract.Document.COLUMN_DISPLAY_NAME,
          DocumentsContract.Document.COLUMN_MIME_TYPE,
        )
        try {
          appContext.contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
            val idCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
            val nameCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
            val mimeCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_MIME_TYPE)
            while (cursor.moveToNext()) {
              val childId = if (idCol >= 0) cursor.getString(idCol) else continue
              val name = if (nameCol >= 0) cursor.getString(nameCol) ?: "" else ""
              val mime = if (mimeCol >= 0) cursor.getString(mimeCol) ?: "" else ""
              if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                scanDir(childId, depth + 1)
              } else {
                val ext = name.substringAfterLast('.', "").lowercase()
                val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, childId)
                if (ext in audioExts) {
                  foundDocs.add(Triple(childId, docUri, name))
                } else if ((ext == "m3u8" || ext == "m3u") && m3uOrder == null) {
                  try {
                    val raw = appContext.contentResolver.openInputStream(docUri)?.use { it.readBytes() }
                    if (raw != null) {
                      m3uOrder = decodeTextAuto(raw)
                        .lines()
                        .map { it.trim() }
                        .filter { it.isNotEmpty() && !it.startsWith("#") }
                        .map { it.substringAfterLast('/').substringAfterLast('\\').lowercase() }
                    }
                  } catch (_: Exception) {
                  }
                }
              }
            }
          }
        } catch (_: Exception) {
        }
      }

      val rootDocId = DocumentsContract.getTreeDocumentId(treeUri)
      scanDir(rootDocId, 0)

      if (foundDocs.isEmpty()) {
        showToast("NO SUPPORTED AUDIO FILES IN ${folderLabel.uppercase()}")
        return@launch
      }

      // Preserve M3U8 playlist order if present; otherwise sort naturally by filename
      val orderedDocs = m3uOrder?.let { order ->
        val orderMap = order.withIndex().associate { (i, n) -> n to i }
        foundDocs.sortedWith(compareBy({ orderMap[it.third.lowercase()] ?: Int.MAX_VALUE }, { it.third.lowercase() }))
      } ?: foundDocs.sortedBy { it.third.lowercase() }

      val importDir = File(appContext.filesDir, "imported_audio").apply { mkdirs() }
      val importedPaths = mutableListOf<String>()

      for ((docId, docUri, displayName) in orderedDocs) {
        // Fast zero-copy path when file is readable directly on /storage/emulated/0/...
        val directPath = resolveDirectStoragePath(docId)
        if (directPath != null && File(directPath).let { it.exists() && it.canRead() && it.length() > 0L }) {
          importedPaths.add(directPath)
          continue
        }

        // Fallback: copy via SAF into app-private imported_audio cache
        val safeName = displayName.replace(Regex("[^A-Za-z0-9._ -]"), "_")
        val prefix = shortHash(docUri.toString())
        val destFile = File(importDir, "${prefix}_$safeName")
        if (!destFile.exists() || destFile.length() == 0L) {
          try {
            appContext.contentResolver.openInputStream(docUri)?.use { input ->
              destFile.outputStream().use { output -> input.copyTo(output) }
            }
          } catch (_: Exception) {
            continue
          }
        }
        if (destFile.exists() && destFile.length() > 0L) {
          importedPaths.add(destFile.absolutePath)
        }
      }

      if (importedPaths.isNotEmpty()) {
        val arr = JSONArray()
        importedPaths.forEach { arr.put(it) }
        val added = SonoraNative.nativeImportPathsJson(arr.toString())
        refreshSnapshotInternal()
        SonoraPlaybackService.sendAction(appContext, SonoraPlaybackService.ACTION_REFRESH)
        showToast("IMPORTED $added TRACKS FROM ${folderLabel.uppercase()}")
      } else {
        showToast("COULD NOT READ AUDIO FILES IN ${folderLabel.uppercase()}")
      }
    }
  }

  private fun resolveTreeFolderName(treeUri: Uri): String {
    return try {
      val docId = DocumentsContract.getTreeDocumentId(treeUri)
      docId.substringAfterLast(':').substringAfterLast('/').ifBlank { "Folder" }
    } catch (_: Exception) {
      "Folder"
    }
  }

  private fun resolveDirectStoragePath(docId: String): String? {
    val colon = docId.indexOf(':')
    if (colon <= 0) return null
    val volume = docId.substring(0, colon)
    val rel = docId.substring(colon + 1).trimStart('/')
    return if (volume.equals("primary", ignoreCase = true)) {
      "/storage/emulated/0/$rel"
    } else {
      "/storage/$volume/$rel"
    }
  }

  fun importAudioUris(uris: List<Uri>) {
    if (uris.isEmpty()) return
    viewModelScope.launch(Dispatchers.IO) {
      val importDir = File(appContext.filesDir, "imported_audio").apply { mkdirs() }
      val importedPaths = mutableListOf<String>()
      for (uri in uris) {
        val displayName = resolveDisplayName(uri) ?: "track_${System.currentTimeMillis()}.flac"
        val safeName = displayName.replace(Regex("[^A-Za-z0-9._ -]"), "_")
        val prefix = shortHash(uri.toString())
        val destFile = File(importDir, "${prefix}_$safeName")
        if (!destFile.exists() || destFile.length() == 0L) {
          try {
            appContext.contentResolver.openInputStream(uri)?.use { input ->
              destFile.outputStream().use { output -> input.copyTo(output) }
            }
          } catch (_: Exception) {
            continue
          }
        }
        if (destFile.exists() && destFile.length() > 0L) {
          importedPaths.add(destFile.absolutePath)
        }
      }
      if (importedPaths.isNotEmpty()) {
        val arr = JSONArray()
        importedPaths.forEach { arr.put(it) }
        SonoraNative.nativeImportPathsJson(arr.toString())
        refreshSnapshotInternal()
        SonoraPlaybackService.sendAction(appContext, SonoraPlaybackService.ACTION_REFRESH)
      } else {
        showToast("NO SUPPORTED AUDIO FILES IMPORTED")
      }
    }
  }

  fun importLyricsUri(uri: Uri) {
    viewModelScope.launch(Dispatchers.IO) {
      try {
        val name = resolveDisplayName(uri) ?: "uploaded.lrc"
        val bytes = appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return@launch
        val text = decodeTextAuto(bytes)
        SonoraNative.nativeUploadLyricsText(text, "Uploaded · $name")
        refreshSnapshotInternal()
      } catch (e: Exception) {
        showToast("LYRICS UPLOAD FAILED · ${e.message}")
      }
    }
  }

  fun saveLyricsText(rawText: String, sourceLabel: String = "Custom Transcript") =
    runEngineAction { SonoraNative.nativeUploadLyricsText(rawText, sourceLabel) }

  fun setLyricsOffsetMs(offsetMs: Long) =
    runEngineAction { SonoraNative.nativeSetLyricsOffsetMs(offsetMs) }

  fun fetchOnlineLyrics() {
    val info = _state.value.trackInfo ?: return
    val title = info.title.trim()
    val artist = info.artist.trim()
    if (title.isEmpty() && artist.isEmpty()) return

    _fetchingLyrics.value = true
    viewModelScope.launch(Dispatchers.IO) {
      try {
        val fetched = queryLrclib(artist, title)
        if (fetched != null) {
          SonoraNative.nativeUploadLyricsText(fetched.first, fetched.second)
          refreshSnapshotInternal()
        } else {
          showToast("NO ONLINE LYRICS FOUND ON LRCLIB")
        }
      } catch (e: Exception) {
        showToast("ONLINE LYRICS LOOKUP FAILED")
      } finally {
        _fetchingLyrics.value = false
      }
    }
  }

  fun reloadPlugins() {
    runEngineAction {
      SonoraNative.nativeReloadPlugins()
      refreshPluginsInternal()
    }
  }

  fun installStarterPlugins() {
    runEngineAction {
      SonoraNative.nativeInstallStarterPlugins()
      refreshPluginsInternal()
    }
  }

  fun importPluginFromUri(uri: Uri) {
    viewModelScope.launch(Dispatchers.IO) {
      try {
        val bytes = appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return@launch
        val text = decodeTextAuto(bytes)
        val msg = SonoraNative.nativeImportPluginJson(text)
        refreshPluginsInternal()
        showToast(msg)
      } catch (e: Exception) {
        showToast("PLUGIN IMPORT FAILED · ${e.message}")
      }
    }
  }

  fun setPluginEnabled(pluginId: String, enabled: Boolean) {
    runEngineAction {
      SonoraNative.nativeSetPluginEnabled(pluginId, enabled)
      refreshPluginsInternal()
    }
  }

  fun setPluginParam(pluginId: String, paramId: String, value: Float) {
    viewModelScope.launch(Dispatchers.Default) {
      SonoraNative.nativeSetPluginParam(pluginId, paramId, value)
      refreshPluginsInternal()
    }
  }

  fun movePlugin(pluginId: String, direction: Int) {
    runEngineAction {
      SonoraNative.nativeMovePlugin(pluginId, direction)
      refreshPluginsInternal()
    }
  }

  fun resetPluginParams(pluginId: String) {
    runEngineAction {
      SonoraNative.nativeResetPluginParams(pluginId)
      refreshPluginsInternal()
    }
  }

  fun deletePlugin(pluginId: String) {
    runEngineAction {
      SonoraNative.nativeDeletePlugin(pluginId)
      refreshPluginsInternal()
    }
  }

  private fun queryLrclib(artist: String, title: String): Pair<String, String>? {
    val encA = URLEncoder.encode(artist, "UTF-8")
    val encT = URLEncoder.encode(title, "UTF-8")
    // 1. Exact lookup
    httpGetString("https://lrclib.net/api/get?artist_name=$encA&track_name=$encT")?.let { body ->
      parseLrclibObject(JSONObject(body))?.let { return it }
    }
    // 2. Fallback search
    val q = URLEncoder.encode("$artist $title".trim(), "UTF-8")
    httpGetString("https://lrclib.net/api/search?q=$q")?.let { body ->
      val arr = JSONArray(body)
      for (i in 0 until arr.length()) {
        val obj = arr.optJSONObject(i) ?: continue
        parseLrclibObject(obj)?.let { return it }
      }
    }
    return null
  }

  private fun parseLrclibObject(obj: JSONObject): Pair<String, String>? {
    val synced = obj.optString("syncedLyrics", "").trim()
    if (synced.isNotEmpty() && synced != "null") return synced to "LRCLIB (Synced)"
    val plain = obj.optString("plainLyrics", "").trim()
    if (plain.isNotEmpty() && plain != "null") return plain to "LRCLIB (Plain)"
    return null
  }

  private fun httpGetString(urlStr: String): String? {
    val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
      connectTimeout = 6000
      readTimeout = 6000
      setRequestProperty("User-Agent", "SonoraHiResPlayer/1.0")
    }
    return try {
      if (conn.responseCode in 200..299) {
        conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
      } else null
    } finally {
      conn.disconnect()
    }
  }

  private fun resolveDisplayName(uri: Uri): String? {
    appContext.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
      if (c.moveToFirst()) {
        val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
        if (idx >= 0) return c.getString(idx)
      }
    }
    return uri.lastPathSegment
  }

  private fun shortHash(input: String): String {
    val md = MessageDigest.getInstance("SHA-256").digest(input.toByteArray())
    return md.take(5).joinToString("") { "%02x".format(it) }
  }

  fun checkForUpdates(manual: Boolean = true) {
    if (_updateState.value.isBusy) return
    viewModelScope.launch(Dispatchers.IO) {
      checkForUpdatesInternal(manual)
    }
  }

  private fun checkForUpdatesInternal(manual: Boolean) {
    if (_updateState.value.isBusy) return
    _updateState.value = AndroidUpdateState.Checking
    try {
      val release = SonoraUpdater.fetchLatestRelease()
      val checkedAt = SonoraUpdater.markCheckedNow(appContext)
      _updatePrefs.value = _updatePrefs.value.copy(lastCheckedSecs = checkedAt)

      if (!SonoraUpdater.isNewerVersion(installedVersion, release.version)) {
        _updateState.value = AndroidUpdateState.UpToDate(release.version, checkedAt)
        return
      }

      val staged = SonoraUpdater.stagedApkFile(appContext, release)
      if (staged != null) {
        _updateState.value = AndroidUpdateState.ReadyToInstall(release, staged)
        return
      }

      val prefs = _updatePrefs.value
      val isSkipped = !manual && prefs.skippedVersion == release.version
      if (!isSkipped && prefs.autoDownloadApk && release.downloadUrl != null) {
        downloadReleaseInternal(release)
      } else {
        _updateState.value = AndroidUpdateState.Available(release)
      }
    } catch (e: Exception) {
      if (manual) {
        _updateState.value = AndroidUpdateState.Error(e.message ?: "Network error")
      } else {
        _updateState.value = AndroidUpdateState.Idle
      }
    }
  }

  fun downloadUpdate(release: AndroidReleaseInfo) {
    if (_updateState.value.isBusy) return
    viewModelScope.launch(Dispatchers.IO) {
      downloadReleaseInternal(release)
    }
  }

  private fun downloadReleaseInternal(release: AndroidReleaseInfo) {
    _updateState.value = AndroidUpdateState.Downloading(release, 0L, release.assetSize)
    try {
      val apkFile = SonoraUpdater.downloadApk(appContext, release) { dl, total ->
        _updateState.value = AndroidUpdateState.Downloading(release, dl, total)
      }
      _updateState.value = AndroidUpdateState.ReadyToInstall(release, apkFile)
      showToast("SONORA v${release.version} READY TO INSTALL")
    } catch (e: Exception) {
      _updateState.value = AndroidUpdateState.Error(e.message ?: "Download failed")
    }
  }

  fun installDownloadedApk(apkFile: File, release: AndroidReleaseInfo) {
    val guidance = SonoraUpdater.launchApkInstaller(appContext, apkFile, release)
    if (guidance != null) {
      showToast(guidance)
    }
  }

  fun updateAutoUpdatePrefs(transform: (UpdatePrefsUi) -> UpdatePrefsUi) {
    val updated = transform(_updatePrefs.value)
    _updatePrefs.value = updated
    SonoraUpdater.savePrefs(appContext, updated)
  }

  fun skipUpdateVersion(version: String) {
    updateAutoUpdatePrefs { it.copy(skippedVersion = version) }
    showToast("SKIPPED SONORA v$version")
  }

  fun openCurrentPatchNotes() {
    _patchNotes.value = PatchNotesDialogData(
      version = installedVersion,
      title = SonoraUpdater.CURRENT_RELEASE_TITLE,
      notes = SonoraUpdater.CURRENT_RELEASE_NOTES,
    )
  }

  fun dismissPatchNotes() {
    _patchNotes.value = null
  }

  fun openExternalUrl(url: String) {
    SonoraUpdater.openUrl(appContext, url)
  }

  private fun decodeTextAuto(bytes: ByteArray): String {
    if (bytes.size >= 2) {
      if (bytes[0] == 0xFF.toByte() && bytes[1] == 0xFE.toByte()) {
        return String(bytes, 2, bytes.size - 2, Charsets.UTF_16LE)
      }
      if (bytes[0] == 0xFE.toByte() && bytes[1] == 0xFF.toByte()) {
        return String(bytes, 2, bytes.size - 2, Charsets.UTF_16BE)
      }
    }
    return String(bytes, Charsets.UTF_8).removePrefix("\uFEFF")
  }
}
