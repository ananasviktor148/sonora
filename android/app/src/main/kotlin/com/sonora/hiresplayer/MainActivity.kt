package com.sonora.hiresplayer

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.sonora.hiresplayer.ui.*
import com.sonora.hiresplayer.ui.theme.*

private enum class MobileTab(val label: String, val a11yLabel: String) {
  Playing("Playing", "Now Playing"),
  Playlists("Lists", "Playlists and Queue"),
  Lyrics("Lyrics", "Synced Lyrics"),
  Dsp("DSP", "DSP Engine and Plugins"),
  MixEq("Mix/EQ", "Mixer and 10-Band Equalizer"),
}

private fun tabIcon(tab: MobileTab): ImageVector = when (tab) {
  MobileTab.Playing -> SonoraIconPlaying
  MobileTab.Playlists -> SonoraIconQueue
  MobileTab.Lyrics -> SonoraIconLyrics
  MobileTab.Dsp -> SonoraIconTune
  MobileTab.MixEq -> SonoraIconEqualizer
}

private fun missingRuntimePermissions(context: Context): List<String> = buildList {
  if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
    if (ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
      PackageManager.PERMISSION_GRANTED
    ) add(Manifest.permission.POST_NOTIFICATIONS)
    if (ContextCompat.checkSelfPermission(context, Manifest.permission.READ_MEDIA_AUDIO) !=
      PackageManager.PERMISSION_GRANTED
    ) add(Manifest.permission.READ_MEDIA_AUDIO)
  } else {
    if (ContextCompat.checkSelfPermission(context, Manifest.permission.READ_EXTERNAL_STORAGE) !=
      PackageManager.PERMISSION_GRANTED
    ) add(Manifest.permission.READ_EXTERNAL_STORAGE)
  }
}

private fun openAppSettings(context: Context) {
  try {
    val intent = Intent(
      Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
      Uri.fromParts("package", context.packageName, null),
    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(intent)
  } catch (_: Exception) {
  }
}

class MainActivity : ComponentActivity() {

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)

    val darkArgb = DarkSonoraColors.ground.toArgb()
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(darkArgb),
      navigationBarStyle = SystemBarStyle.dark(darkArgb),
    )

    setContent {
      SonoraAppRoot()
    }
  }

  override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
    return when (keyCode) {
      KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, KeyEvent.KEYCODE_HEADSETHOOK -> {
        if (event?.repeatCount == 0) {
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_TOGGLE)
        }
        true
      }
      KeyEvent.KEYCODE_MEDIA_PLAY -> {
        if (event?.repeatCount == 0) {
          SonoraNative.nativePlay()
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_REFRESH)
        }
        true
      }
      KeyEvent.KEYCODE_MEDIA_PAUSE -> {
        if (event?.repeatCount == 0) {
          SonoraNative.nativePause()
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_REFRESH)
        }
        true
      }
      KeyEvent.KEYCODE_MEDIA_NEXT -> {
        if (event?.repeatCount == 0) {
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_NEXT)
        }
        true
      }
      KeyEvent.KEYCODE_MEDIA_PREVIOUS -> {
        if (event?.repeatCount == 0) {
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_PREV)
        }
        true
      }
      KeyEvent.KEYCODE_MEDIA_STOP -> {
        if (event?.repeatCount == 0) {
          SonoraNative.nativeStop()
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_REFRESH)
        }
        true
      }
      KeyEvent.KEYCODE_MEDIA_FAST_FORWARD -> {
        val snap = SonoraJsonParser.parseSnapshot(SonoraNative.nativeGetStateJson())
        if (snap.duration > 0.0) {
          SonoraNative.nativeSeek((snap.position + 10.0).coerceIn(0.0, snap.duration))
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_REFRESH)
        }
        true
      }
      KeyEvent.KEYCODE_MEDIA_REWIND -> {
        val snap = SonoraJsonParser.parseSnapshot(SonoraNative.nativeGetStateJson())
        if (snap.duration > 0.0) {
          SonoraNative.nativeSeek((snap.position - 10.0).coerceIn(0.0, snap.duration))
          SonoraPlaybackService.sendAction(this, SonoraPlaybackService.ACTION_REFRESH)
        }
        true
      }
      else -> super.onKeyDown(keyCode, event)
    }
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SonoraAppRoot(vm: SonoraViewModel = viewModel()) {
  val context = LocalContext.current
  val state by vm.state.collectAsStateWithLifecycle()
  val visualizer by vm.visualizer.collectAsStateWithLifecycle()
  val coverBitmap by vm.coverBitmap.collectAsStateWithLifecycle()
  val snackbarEvent by vm.snackbarEvent.collectAsStateWithLifecycle()
  val importProgress by vm.importProgress.collectAsStateWithLifecycle()
  val dismissedError by vm.dismissedError.collectAsStateWithLifecycle()
  val fetchingLyrics by vm.fetchingLyrics.collectAsStateWithLifecycle()
  val pluginsState by vm.plugins.collectAsStateWithLifecycle()
  val updateState by vm.updateState.collectAsStateWithLifecycle()
  val updatePrefs by vm.updatePrefs.collectAsStateWithLifecycle()
  val patchNotesData by vm.patchNotes.collectAsStateWithLifecycle()

  var activeTab by rememberSaveable { mutableStateOf(MobileTab.Playing) }
  var showUpdateDialog by remember { mutableStateOf(false) }
  var showOverflowSheet by remember { mutableStateOf(false) }
  var missingPerms by remember { mutableStateOf(missingRuntimePermissions(context)) }
  var dismissedPermBanner by rememberSaveable { mutableStateOf(false) }

  val snackbarHostState = remember { SnackbarHostState() }
  val saveableStateHolder = rememberSaveableStateHolder()
  val lifecycleOwner = LocalLifecycleOwner.current

  DisposableEffect(lifecycleOwner, context) {
    val observer = LifecycleEventObserver { _, event ->
      if (event == Lifecycle.Event.ON_RESUME) {
        missingPerms = missingRuntimePermissions(context)
      }
    }
    lifecycleOwner.lifecycle.addObserver(observer)
    onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
  }

  BackHandler(enabled = activeTab != MobileTab.Playing) {
    activeTab = MobileTab.Playing
  }

  val permLauncher = rememberLauncherForActivityResult(
    contract = ActivityResultContracts.RequestMultiplePermissions(),
  ) {
    missingPerms = missingRuntimePermissions(context)
  }

  val audioPicker = rememberLauncherForActivityResult(
    contract = ActivityResultContracts.OpenMultipleDocuments(),
  ) { uris ->
    if (uris.isNotEmpty()) {
      vm.importAudioUris(uris)
    }
  }

  val lyricsPicker = rememberLauncherForActivityResult(
    contract = ActivityResultContracts.OpenDocument(),
  ) { uri ->
    if (uri != null) {
      vm.importLyricsUri(uri)
    }
  }

  val pluginImportLauncher = rememberLauncherForActivityResult(
    contract = ActivityResultContracts.OpenDocument(),
  ) { uri ->
    if (uri != null) {
      vm.importPluginFromUri(uri)
    }
  }

  // Narrow MIME filter to audio & playlists (keep application/octet-stream for DSD .dsf/.dff)
  val openAudioFiles = {
    audioPicker.launch(
      arrayOf(
        "audio/*",
        "audio/x-mpegurl",
        "application/vnd.apple.mpegurl",
        "application/ogg",
        "application/octet-stream",
      ),
    )
  }
  val openLyricsFile = { lyricsPicker.launch(arrayOf("text/*", "application/octet-stream")) }

  LaunchedEffect(snackbarEvent?.id) {
    val event = snackbarEvent ?: return@LaunchedEffect
    try {
      val result = snackbarHostState.showSnackbar(
        message = event.message,
        actionLabel = event.actionLabel,
        withDismissAction = true,
        duration = if (event.actionLabel != null) SnackbarDuration.Long else SnackbarDuration.Short,
      )
      if (result == SnackbarResult.ActionPerformed) {
        event.onAction?.invoke()
      }
    } finally {
      vm.dismissSnackbar(event.id)
    }
  }

  SonoraTheme(themeMode = state.config.themeMode) {
    val activity = context as? ComponentActivity
    val isDarkNow = isAtelierDark
    val barArgb = Ground.toArgb()
    SideEffect {
      activity?.enableEdgeToEdge(
        statusBarStyle = if (isDarkNow) SystemBarStyle.dark(barArgb) else SystemBarStyle.light(barArgb, barArgb),
        navigationBarStyle = if (isDarkNow) SystemBarStyle.dark(barArgb) else SystemBarStyle.light(barArgb, barArgb),
      )
    }

    val hasUpdateBadge = updateState.releaseOrNull != null
    val activePluginCount = pluginsState.activeDspCount + pluginsState.activeExtCount

    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
      val useNavigationRail = maxWidth >= 600.dp

      Scaffold(
        containerColor = Ground,
        snackbarHost = {
          SnackbarHost(hostState = snackbarHostState) { data ->
            Snackbar(
              snackbarData = data,
              containerColor = SurfaceAlt,
              contentColor = Ink,
              actionColor = Signal,
              dismissActionContentColor = InkDim,
              shape = RoundedCornerShape(6.dp),
            )
          }
        },
        topBar = {
          Column(
            modifier = Modifier
              .fillMaxWidth()
              .background(Surface)
              .statusBarsPadding(),
          ) {
            Row(
              modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp, vertical = 8.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Box(
                modifier = Modifier
                  .size(8.dp)
                  .clip(RoundedCornerShape(2.dp))
                  .background(Signal),
              )
              Spacer(Modifier.width(10.dp))
              Text(
                text = "SONORA",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                color = Ink,
                maxLines = 1,
              )

              Spacer(Modifier.width(12.dp))

              state.trackInfo?.let { info ->
                val pill = if (info.isDsd) info.codec else "${info.format} · ${formatRate(state.outputSampleRate)}"
                Box(
                  modifier = Modifier
                    .weight(1f, fill = false)
                    .clip(RoundedCornerShape(6.dp))
                    .background(Ground)
                    .border(1.dp, Rule, RoundedCornerShape(6.dp))
                    .padding(horizontal = 9.dp, vertical = 4.dp),
                ) {
                  Text(
                    text = pill,
                    style = MaterialTheme.typography.labelSmall,
                    color = if (info.isDsd) Brass else if (state.upsampled) Signal else Mint,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                  )
                }
              }

              Spacer(Modifier.weight(1f))

              AtelierIconButton(
                icon = SonoraIconAdd,
                contentDescription = "Add audio files",
                onClick = openAudioFiles,
                tint = Signal,
                containerColor = Color.Transparent,
                borderColor = null,
                iconSize = 22,
              )

              Spacer(Modifier.width(2.dp))

              Box(contentAlignment = Alignment.TopEnd) {
                AtelierIconButton(
                  icon = SonoraIconMore,
                  contentDescription = if (hasUpdateBadge) "More options, update available" else "More options",
                  onClick = {
                    missingPerms = missingRuntimePermissions(context)
                    showOverflowSheet = true
                  },
                  tint = Ink,
                  containerColor = Color.Transparent,
                  borderColor = null,
                  iconSize = 22,
                )
                if (hasUpdateBadge) {
                  Box(
                    modifier = Modifier
                      .padding(top = 8.dp, end = 8.dp)
                      .size(8.dp)
                      .clip(CircleShape)
                      .background(Signal),
                  )
                }
              }
            }
            SwissHairline()
          }
        },
        bottomBar = {
          Column(
            modifier = Modifier
              .fillMaxWidth()
              .background(Surface)
              .navigationBarsPadding(),
          ) {
            if (activeTab != MobileTab.Playing && state.trackInfo != null) {
              MiniTransportBar(
                state = state,
                onOpenNowPlaying = { activeTab = MobileTab.Playing },
                onPrev = { vm.prevTrack() },
                onTogglePlayPause = { vm.togglePlayPause() },
                onNext = { vm.nextTrack() },
              )
            }

            if (!useNavigationRail) {
              SwissHairline()
              NavigationBar(
                containerColor = Surface,
                contentColor = Ink,
                tonalElevation = 0.dp,
              ) {
                MobileTab.entries.forEach { tab ->
                  val selected = activeTab == tab
                  val dspBadgeActive = tab == MobileTab.Dsp && (activePluginCount > 0 || state.upsampled)
                  NavigationBarItem(
                    selected = selected,
                    onClick = { activeTab = tab },
                    icon = {
                      Box(contentAlignment = Alignment.TopEnd) {
                        Icon(
                          imageVector = tabIcon(tab),
                          contentDescription = null,
                          modifier = Modifier.size(22.dp),
                        )
                        if (dspBadgeActive) {
                          Box(
                            modifier = Modifier
                              .offset(x = 4.dp, y = (-2).dp)
                              .size(6.dp)
                              .clip(CircleShape)
                              .background(Signal),
                          )
                        }
                      }
                    },
                    label = {
                      Text(
                        text = tab.label,
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                      )
                    },
                    alwaysShowLabel = true,
                    colors = NavigationBarItemDefaults.colors(
                      selectedIconColor = Signal,
                      selectedTextColor = Ink,
                      indicatorColor = SurfaceAlt,
                      unselectedIconColor = InkMute,
                      unselectedTextColor = InkDim,
                    ),
                    modifier = Modifier.semantics {
                      contentDescription = tab.a11yLabel
                      if (dspBadgeActive) {
                        stateDescription = "DSP or plugins active"
                      }
                    },
                  )
                }
              }
            }
          }
        },
      ) { innerPadding ->
        Row(
          modifier = Modifier
            .fillMaxSize()
            .padding(innerPadding),
        ) {
          if (useNavigationRail) {
            NavigationRail(
              containerColor = Surface,
              contentColor = Ink,
            ) {
              Spacer(Modifier.height(8.dp))
              MobileTab.entries.forEach { tab ->
                val selected = activeTab == tab
                val dspBadgeActive = tab == MobileTab.Dsp && (activePluginCount > 0 || state.upsampled)
                NavigationRailItem(
                  selected = selected,
                  onClick = { activeTab = tab },
                  icon = {
                    Box(contentAlignment = Alignment.TopEnd) {
                      Icon(
                        imageVector = tabIcon(tab),
                        contentDescription = null,
                        modifier = Modifier.size(22.dp),
                      )
                      if (dspBadgeActive) {
                        Box(
                          modifier = Modifier
                            .offset(x = 4.dp, y = (-2).dp)
                            .size(6.dp)
                            .clip(CircleShape)
                            .background(Signal),
                        )
                      }
                    }
                  },
                  label = {
                    Text(
                      text = tab.label,
                      style = MaterialTheme.typography.labelSmall,
                      fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                      maxLines = 1,
                    )
                  },
                  alwaysShowLabel = true,
                  colors = NavigationRailItemDefaults.colors(
                    selectedIconColor = Signal,
                    selectedTextColor = Ink,
                    indicatorColor = SurfaceAlt,
                    unselectedIconColor = InkMute,
                    unselectedTextColor = InkDim,
                  ),
                  modifier = Modifier.semantics {
                    contentDescription = tab.a11yLabel
                    if (dspBadgeActive) {
                      stateDescription = "DSP or plugins active"
                    }
                  },
                )
              }
            }
            Box(
              modifier = Modifier
                .fillMaxHeight()
                .width(1.dp)
                .background(Rule),
            )
          }

          Column(modifier = Modifier.weight(1f).fillMaxHeight()) {
            // Global Hoisted Error Banner (visible across ALL tabs)
            val activeError = state.errorMessage?.takeIf { it.isNotBlank() && it != dismissedError }
            if (activeError != null) {
              GlobalErrorBanner(
                message = activeError,
                onDismiss = { vm.dismissError(activeError) },
              )
            }

            // Determinate Import Progress Banner with Cancel
            importProgress?.let { progress ->
              ImportProgressBanner(
                progress = progress,
                onCancel = { vm.cancelImport() },
              )
            }

            // Non-intrusive Permission Rationale Banner (replaces cold-start system dialog)
            if (missingPerms.isNotEmpty() && !dismissedPermBanner) {
              PermissionRationaleBanner(
                onGrant = { permLauncher.launch(missingPerms.toTypedArray()) },
                onSettings = { openAppSettings(context) },
                onDismiss = { dismissedPermBanner = true },
              )
            }

            Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
              saveableStateHolder.SaveableStateProvider(activeTab.name) {
                when (activeTab) {
                  MobileTab.Playing -> NowPlayingScreen(
                    state = state,
                    visualizer = visualizer,
                    coverBitmap = coverBitmap,
                    onTogglePlayPause = { vm.togglePlayPause() },
                    onStop = { vm.stop() },
                    onPrev = { vm.prevTrack() },
                    onNext = { vm.nextTrack() },
                    onSeek = { vm.seekTo(it) },
                    onToggleShuffle = { vm.toggleShuffle() },
                    onCycleRepeat = { vm.cycleRepeat() },
                    onSetVolume = { vm.setVolume(it) },
                    onToggleMute = { vm.toggleMute() },
                    onCycleAutoVolume = { vm.cycleAutoVolume() },
                    onOpenFiles = openAudioFiles,
                    onRestoreReferences = { vm.restoreStudioReferences() },
                    onJumpToDsp = { activeTab = MobileTab.Dsp },
                    onJumpToEq = { activeTab = MobileTab.MixEq },
                  )

                  MobileTab.Playlists -> PlaylistsScreen(
                    state = state,
                    onOpenAudioFiles = openAudioFiles,
                    onImportAudioFolder = { uri, newName -> vm.importAudioFolder(uri, newName) },
                    onPlayTrack = { pid, idx -> vm.loadTrack(pid, idx, true) },
                    onQueuePlayNext = { pid, idx -> vm.queuePlayNext(pid, idx) },
                    onQueueAddUpNext = { pid, idx -> vm.queueAddUpNext(pid, idx) },
                    onPlayUpNextAt = { vm.playUpNextAt(it) },
                    onRemoveUpNext = { vm.removeUpNext(it) },
                    onClearUpNext = { vm.clearUpNext() },
                    onCreatePlaylist = { name, copy, seed -> vm.createPlaylist(name, copy, seed) },
                    onSwitchPlaylist = { vm.switchPlaylist(it) },
                    onRenamePlaylist = { id, name -> vm.renamePlaylist(id, name) },
                    onDuplicatePlaylist = { vm.duplicatePlaylist(it) },
                    onDeletePlaylist = { vm.deletePlaylist(it) },
                    onAddTrackToPlaylist = { tid, idx -> vm.addTrackToPlaylist(tid, idx) },
                    onMoveTrack = { from, to -> vm.moveTrack(from, to) },
                    onRemoveTrack = { vm.removeTrack(it) },
                    onClearActive = { vm.clearActivePlaylist() },
                    onRestoreReferences = { vm.restoreStudioReferences() },
                  )

                  MobileTab.Lyrics -> LyricsScreen(
                    state = state,
                    fetchingOnline = fetchingLyrics,
                    onUploadLyricsFile = openLyricsFile,
                    onFetchOnlineLyrics = { vm.fetchOnlineLyrics() },
                    onSaveLyricsText = { vm.saveLyricsText(it) },
                    onSetOffsetMs = { vm.setLyricsOffsetMs(it) },
                    onSeek = { vm.seekTo(it) },
                    onUpdateFontSize = { sz -> vm.updateConfig { it.copy(lyricsFontSize = sz) } },
                    onToggleAutoScroll = { vm.updateConfig { it.copy(lyricsAutoScroll = !it.lyricsAutoScroll) } },
                  )

                  MobileTab.Dsp -> DspScreen(
                    state = state,
                    onUpdateConfig = { vm.updateConfig(it) },
                    onReanalyzeAutoVolume = { vm.reanalyzeAutoVolume() },
                    pluginsContent = {
                      PluginsScreen(
                        plugins = pluginsState,
                        onReload = { vm.reloadPlugins() },
                        onInstallStarterPack = { vm.installStarterPlugins() },
                        onImportJson = { pluginImportLauncher.launch(arrayOf("application/json", "*/*")) },
                        onToggleEnabled = { id, en -> vm.setPluginEnabled(id, en) },
                        onGrantConsentAndEnable = { id -> vm.grantPluginConsentAndEnable(id) },
                        onSetParam = { id, pid, v -> vm.setPluginParam(id, pid, v) },
                        onMovePlugin = { id, dir -> vm.movePlugin(id, dir) },
                        onResetParams = { vm.resetPluginParams(it) },
                        onDeletePlugin = { vm.deletePlugin(it) },
                      )
                    },
                    activePluginCount = activePluginCount,
                  )

                  MobileTab.MixEq -> MixEqScreen(
                    state = state,
                    visualizer = visualizer,
                    onUpdateConfig = { vm.updateConfig(it) },
                    onToggleMuteChannel = { vm.toggleChannelMute(it) },
                    onToggleSoloChannel = { vm.toggleChannelSolo(it) },
                    onResetMuteSolo = { vm.resetMuteSolo() },
                  )
                }
              }
            }
          }
        }

        if (showOverflowSheet) {
          OverflowMenuSheet(
            themeMode = state.config.themeMode,
            installedVersion = vm.installedVersion,
            updateState = updateState,
            missingPermissionsCount = missingPerms.size,
            onSelectTheme = { mode -> vm.updateConfig { it.copy(themeMode = mode) } },
            onOpenUpdates = {
              showOverflowSheet = false
              showUpdateDialog = true
            },
            onOpenPatchNotes = {
              showOverflowSheet = false
              vm.openCurrentPatchNotes()
            },
            onGrantPermissions = {
              showOverflowSheet = false
              if (missingPerms.isNotEmpty()) {
                permLauncher.launch(missingPerms.toTypedArray())
              } else {
                openAppSettings(context)
              }
            },
            onOpenSettings = {
              showOverflowSheet = false
              openAppSettings(context)
            },
            onDismiss = { showOverflowSheet = false },
          )
        }

        if (showUpdateDialog) {
          SoftwareUpdatesDialog(
            installedVersion = vm.installedVersion,
            state = updateState,
            prefs = updatePrefs,
            onDismiss = { showUpdateDialog = false },
            onCheckNow = { vm.checkForUpdates(manual = true) },
            onDownload = { vm.downloadUpdate(it) },
            onInstall = { apk, rel -> vm.installDownloadedApk(apk, rel) },
            onSkip = {
              vm.skipUpdateVersion(it)
              showUpdateDialog = false
            },
            onToggleAutoCheck = { en -> vm.updateAutoUpdatePrefs { it.copy(autoCheckEnabled = en) } },
            onToggleAutoDownload = { en -> vm.updateAutoUpdatePrefs { it.copy(autoDownloadApk = en) } },
            onOpenPatchNotes = { vm.openCurrentPatchNotes() },
            onOpenUrl = { vm.openExternalUrl(it) },
          )
        }

        patchNotesData?.let { pn ->
          PatchNotesDialog(
            data = pn,
            onDismiss = { vm.dismissPatchNotes() },
            onOpenGitHub = {
              vm.openExternalUrl("${SonoraUpdater.GITHUB_RELEASES_PAGE}/tag/v${pn.version}")
            },
          )
        }
      }
    }
  }
}

@Composable
private fun MiniTransportBar(
  state: SonoraState,
  onOpenNowPlaying: () -> Unit,
  onPrev: () -> Unit,
  onTogglePlayPause: () -> Unit,
  onNext: () -> Unit,
) {
  val info = state.trackInfo ?: return
  val progress = if (state.duration > 0.0) (state.position / state.duration).toFloat().coerceIn(0f, 1f) else 0f
  Column(modifier = Modifier.fillMaxWidth()) {
    Box(
      modifier = Modifier
        .fillMaxWidth()
        .height(2.dp)
        .background(Rule),
    ) {
      if (progress > 0f) {
        Box(
          modifier = Modifier
            .fillMaxWidth(progress)
            .fillMaxHeight()
            .background(Signal),
        )
      }
    }
    Row(
      modifier = Modifier
        .fillMaxWidth()
        .background(SurfaceAlt)
        .clickable(onClick = onOpenNowPlaying)
        .padding(start = 18.dp, end = 10.dp, top = 8.dp, bottom = 8.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Column(modifier = Modifier.weight(1f)) {
        Text(
          text = info.title,
          style = MaterialTheme.typography.titleSmall,
          color = Ink,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(2.dp))
        Text(
          text = "${info.artist.ifBlank { info.format }} · ${formatTime(state.position)} / ${formatTime(state.duration)}",
          style = MaterialTheme.typography.labelSmall,
          color = InkMute,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }
      Spacer(Modifier.width(10.dp))
      AtelierIconButton(
        icon = if (state.isPlaying) SonoraIconPause else SonoraIconPlay,
        contentDescription = if (state.isPlaying) "Pause" else "Play",
        onClick = onTogglePlayPause,
        tint = OnSignal,
        containerColor = Signal,
        borderColor = null,
        iconSize = 20,
      )
      Spacer(Modifier.width(4.dp))
      AtelierIconButton(
        icon = SonoraIconNext,
        contentDescription = "Next track",
        onClick = onNext,
        tint = Ink,
        containerColor = Color.Transparent,
        borderColor = null,
        iconSize = 20,
      )
    }
  }
}

@Composable
private fun GlobalErrorBanner(
  message: String,
  onDismiss: () -> Unit,
) {
  Column(modifier = Modifier.fillMaxWidth()) {
    Row(
      modifier = Modifier
        .fillMaxWidth()
        .background(SurfaceAlt)
        .padding(start = 14.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Column(modifier = Modifier.weight(1f)) {
        Text(
          text = "AUDIO ENGINE NOTICE",
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          color = Alert,
        )
        Text(
          text = message,
          style = MaterialTheme.typography.bodySmall,
          color = Ink,
          maxLines = 3,
          overflow = TextOverflow.Ellipsis,
        )
      }
      Spacer(Modifier.width(8.dp))
      AtelierIconButton(
        icon = SonoraIconClose,
        contentDescription = "Dismiss error",
        onClick = onDismiss,
        tint = Alert,
        borderColor = null,
      )
    }
    SwissHairline(color = Alert)
  }
}

@Composable
private fun ImportProgressBanner(
  progress: ImportProgressUi,
  onCancel: () -> Unit,
) {
  Column(modifier = Modifier.fillMaxWidth()) {
    Column(
      modifier = Modifier
        .fillMaxWidth()
        .background(Surface)
        .padding(horizontal = 14.dp, vertical = 8.dp),
    ) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(modifier = Modifier.weight(1f)) {
          val statusText = if (progress.scanning) {
            "Scanning ${progress.label}…"
          } else {
            val skipPart = if (progress.skipped > 0) " · ${progress.skipped} skipped" else ""
            "Importing ${progress.processed} / ${progress.total}$skipPart"
          }
          Text(
            text = statusText,
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.Bold,
            color = Ink,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
          )
          Text(
            text = progress.label,
            style = MaterialTheme.typography.bodySmall,
            color = InkMute,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
          )
        }
        Spacer(Modifier.width(8.dp))
        SwissGhostButton(
          label = "CANCEL",
          accent = Alert,
          onClick = onCancel,
        )
      }
      Spacer(Modifier.height(6.dp))
      if (progress.scanning || progress.total <= 0) {
        LinearProgressIndicator(
          modifier = Modifier
            .fillMaxWidth()
            .height(4.dp)
            .clip(RoundedCornerShape(2.dp)),
          color = Signal,
          trackColor = Rule,
        )
      } else {
        LinearProgressIndicator(
          progress = { (progress.processed.toFloat() / progress.total.toFloat()).coerceIn(0f, 1f) },
          modifier = Modifier
            .fillMaxWidth()
            .height(4.dp)
            .clip(RoundedCornerShape(2.dp)),
          color = Signal,
          trackColor = Rule,
        )
      }
    }
    SwissHairline()
  }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PermissionRationaleBanner(
  onGrant: () -> Unit,
  onSettings: () -> Unit,
  onDismiss: () -> Unit,
) {
  Column(
    modifier = Modifier
      .fillMaxWidth()
      .background(SurfaceAlt)
      .padding(horizontal = 14.dp, vertical = 10.dp),
  ) {
    Row(verticalAlignment = Alignment.CenterVertically) {
      Text(
        text = "AUDIO & NOTIFICATION ACCESS",
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.Bold,
        color = Brass,
        modifier = Modifier.weight(1f),
      )
      AtelierIconButton(
        icon = SonoraIconClose,
        contentDescription = "Dismiss permissions notice",
        onClick = onDismiss,
        tint = InkDim,
        borderColor = null,
      )
    }
    Text(
      text = "Allow audio library and notification permissions for zero-copy folder playback and lock-screen transport controls.",
      style = MaterialTheme.typography.bodySmall,
      color = InkDim,
    )
    Spacer(Modifier.height(8.dp))
    FlowRow(
      horizontalArrangement = Arrangement.spacedBy(8.dp),
      verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      SwissPrimaryButton(label = "GRANT ACCESS", onClick = onGrant)
      SwissGhostButton(label = "OPEN SETTINGS", onClick = onSettings)
    }
  }
  SwissHairline()
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun OverflowMenuSheet(
  themeMode: String,
  installedVersion: String,
  updateState: AndroidUpdateState,
  missingPermissionsCount: Int,
  onSelectTheme: (String) -> Unit,
  onOpenUpdates: () -> Unit,
  onOpenPatchNotes: () -> Unit,
  onGrantPermissions: () -> Unit,
  onOpenSettings: () -> Unit,
  onDismiss: () -> Unit,
) {
  val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
  ModalBottomSheet(
    onDismissRequest = onDismiss,
    sheetState = sheetState,
    containerColor = Surface,
    contentColor = Ink,
    dragHandle = { BottomSheetDefaults.DragHandle(color = RuleStrong) },
  ) {
    Column(
      modifier = Modifier
        .fillMaxWidth()
        .padding(horizontal = 20.dp)
        .padding(bottom = 24.dp)
        .navigationBarsPadding(),
      verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        Column(modifier = Modifier.weight(1f)) {
          Text("SONORA · ATELIER R1", style = MaterialTheme.typography.titleMedium, color = Ink)
          Text("v$installedVersion · Local Hi-Res Console", style = MaterialTheme.typography.bodySmall, color = InkMute)
        }
        AtelierIconButton(
          icon = SonoraIconClose,
          contentDescription = "Close menu",
          onClick = onDismiss,
          tint = InkDim,
          borderColor = null,
        )
      }

      SwissHairline()

      // Theme Mode Selector with explicit label
      val selectedThemeIdx = when (themeMode) {
        "Light" -> 1
        "Dark" -> 2
        else -> 0
      }
      val themeCaption = when (themeMode) {
        "Light" -> "THEME · LIGHT"
        "Dark" -> "THEME · DARK"
        else -> "THEME · AUTO"
      }
      Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
          Icon(
            imageVector = SonoraIconTheme,
            contentDescription = null,
            tint = InkDim,
            modifier = Modifier.size(18.dp),
          )
          Spacer(Modifier.width(8.dp))
          Text(
            text = themeCaption,
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.Bold,
            color = Ink,
          )
        }
        SwissSegmentedBar(
          options = listOf("AUTO", "LIGHT", "DARK"),
          selectedIndex = selectedThemeIdx,
          onSelect = { idx ->
            val mode = when (idx) {
              1 -> "Light"
              2 -> "Dark"
              else -> "System"
            }
            onSelectTheme(mode)
          },
        )
      }

      SwissHairline()

      // Software Updates
      val (updateBadge, updateColor) = when (updateState) {
        is AndroidUpdateState.Available -> "v${updateState.release.version} NEW" to Signal
        is AndroidUpdateState.Downloading -> "DOWNLOADING" to Brass
        is AndroidUpdateState.ReadyToInstall -> "READY" to Mint
        else -> "v$installedVersion" to InkMute
      }
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(min = 52.dp)
          .clip(RoundedCornerShape(6.dp))
          .background(Ground)
          .border(1.dp, if (updateState.releaseOrNull != null) Signal else Rule, RoundedCornerShape(6.dp))
          .clickable(onClick = onOpenUpdates)
          .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(modifier = Modifier.weight(1f)) {
          Text("Software Updates", style = MaterialTheme.typography.titleSmall, color = Ink)
          Text("Check GitHub Releases & install ARM64 APKs", style = MaterialTheme.typography.bodySmall, color = InkDim)
        }
        Spacer(Modifier.width(8.dp))
        SwissStampTag(updateBadge, updateColor, updateColor)
      }

      // Patch Notes
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(min = 52.dp)
          .clip(RoundedCornerShape(6.dp))
          .background(Ground)
          .border(1.dp, Rule, RoundedCornerShape(6.dp))
          .clickable(onClick = onOpenPatchNotes)
          .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(modifier = Modifier.weight(1f)) {
          Text("What's New (Patch Notes)", style = MaterialTheme.typography.titleSmall, color = Ink)
          Text("Release highlights for v$installedVersion", style = MaterialTheme.typography.bodySmall, color = InkDim)
        }
        Icon(
          imageVector = SonoraIconChevronRight,
          contentDescription = null,
          tint = InkMute,
          modifier = Modifier.size(18.dp),
        )
      }

      // Audio Permissions
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(min = 52.dp)
          .clip(RoundedCornerShape(6.dp))
          .background(Ground)
          .border(1.dp, if (missingPermissionsCount > 0) Brass else Rule, RoundedCornerShape(6.dp))
          .clickable(onClick = onGrantPermissions)
          .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(modifier = Modifier.weight(1f)) {
          Text("Audio & Notification Permissions", style = MaterialTheme.typography.titleSmall, color = Ink)
          Text(
            text = if (missingPermissionsCount > 0) {
              "$missingPermissionsCount permission${if (missingPermissionsCount == 1) "" else "s"} needed for local folders & lock-screen controls"
            } else {
              "All required permissions granted · Tap for App Settings"
            },
            style = MaterialTheme.typography.bodySmall,
            color = InkDim,
          )
        }
        Spacer(Modifier.width(8.dp))
        SwissStampTag(
          text = if (missingPermissionsCount > 0) "GRANT" else "OK",
          textColor = if (missingPermissionsCount > 0) Brass else Mint,
          borderColor = if (missingPermissionsCount > 0) Brass else Mint,
        )
      }

      if (missingPermissionsCount > 0) {
        SwissGhostButton(
          label = "OPEN ANDROID APP SETTINGS",
          onClick = onOpenSettings,
          modifier = Modifier.fillMaxWidth(),
        )
      }
    }
  }
}
