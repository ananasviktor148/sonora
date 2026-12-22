package com.sonora.hiresplayer.ui

import android.net.Uri
import android.provider.DocumentsContract
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.sonora.hiresplayer.*
import com.sonora.hiresplayer.ui.theme.*

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlaylistsScreen(
  state: SonoraState,
  onOpenAudioFiles: () -> Unit,
  onImportAudioFolder: (treeUri: Uri, newPlaylistName: String?) -> Unit,
  onPlayTrack: (playlistId: String, index: Int) -> Unit,
  onQueuePlayNext: (playlistId: String, index: Int) -> Unit,
  onQueueAddUpNext: (playlistId: String, index: Int) -> Unit,
  onPlayUpNextAt: (pos: Int) -> Unit,
  onRemoveUpNext: (pos: Int) -> Unit,
  onClearUpNext: () -> Unit,
  onCreatePlaylist: (name: String, copyCurrent: Boolean, seedIndex: Int) -> Unit,
  onSwitchPlaylist: (id: String) -> Unit,
  onRenamePlaylist: (id: String, newName: String) -> Unit,
  onDuplicatePlaylist: (id: String) -> Unit,
  onDeletePlaylist: (id: String) -> Unit,
  onAddTrackToPlaylist: (targetId: String, sourceIndex: Int) -> Unit,
  onMoveTrack: (from: Int, to: Int) -> Unit,
  onRemoveTrack: (index: Int) -> Unit,
  onClearActive: () -> Unit,
  onRestoreReferences: () -> Unit,
) {
  var searchQuery by rememberSaveable { mutableStateOf("") }
  var reorderMode by rememberSaveable { mutableStateOf(false) }
  var showCreateDialog by remember { mutableStateOf(false) }
  var createSeedTrackIdx by remember { mutableStateOf(-1) }
  var showRenameDialog by remember { mutableStateOf(false) }
  var showDeleteConfirm by remember { mutableStateOf(false) }
  var showPlaylistMenu by remember { mutableStateOf(false) }
  var showSwitcherMenu by remember { mutableStateOf(false) }
  var showUpNextSheet by remember { mutableStateOf(false) }
  var addTrackDialogIdx by remember { mutableStateOf<Int?>(null) }
  var selectedFolderUriForNew by remember { mutableStateOf<Uri?>(null) }

  val addFolderToActivePicker = rememberLauncherForActivityResult(
    contract = ActivityResultContracts.OpenDocumentTree(),
  ) { uri ->
    if (uri != null) {
      onImportAudioFolder(uri, null)
    }
  }

  val pickFolderForCreateDialog = rememberLauncherForActivityResult(
    contract = ActivityResultContracts.OpenDocumentTree(),
  ) { uri ->
    if (uri != null) {
      selectedFolderUriForNew = uri
    }
  }

  val activePl = state.activePlaylist
  val activeId = state.activePlaylistId
  val activeTracks = activePl?.tracks ?: emptyList()
  val isViewingPlaying = state.playingPlaylistId == activeId

  LaunchedEffect(activeTracks.size, searchQuery) {
    if (activeTracks.size < 2 || searchQuery.isNotBlank()) {
      reorderMode = false
    }
  }
  LaunchedEffect(state.upNext.isEmpty()) {
    if (state.upNext.isEmpty()) {
      showUpNextSheet = false
    }
  }

  val filteredIndexed = remember(activeTracks, searchQuery) {
    val q = searchQuery.trim().lowercase()
    activeTracks.mapIndexedNotNull { idx, entry ->
      if (q.isEmpty() ||
        entry.title.lowercase().contains(q) ||
        entry.artist.lowercase().contains(q) ||
        entry.format.lowercase().contains(q) ||
        entry.codec.lowercase().contains(q)
      ) {
        idx to entry
      } else null
    }
  }

  Column(
    modifier = Modifier
      .fillMaxSize()
      .padding(horizontal = 16.dp, vertical = 12.dp),
  ) {
    // ── Playlist Management Card ──
    PlaylistSurfaceCard(fillColor = Surface, borderColor = Rule) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        SwissKicker("PLAYLISTS", color = Brass, modifier = Modifier.weight(1f))
        SwissPrimaryButton(
          label = "+ NEW",
          onClick = {
            createSeedTrackIdx = -1
            selectedFolderUriForNew = null
            showCreateDialog = true
          },
        )
        Box {
          AtelierIconButton(
            icon = SonoraIconMore,
            contentDescription = "Playlist options",
            onClick = { showPlaylistMenu = true },
            tint = Ink,
            containerColor = SurfaceAlt,
            borderColor = RuleStrong,
          )
          DropdownMenu(
            expanded = showPlaylistMenu,
            onDismissRequest = { showPlaylistMenu = false },
            containerColor = SurfaceAlt,
          ) {
            DropdownMenuItem(
              text = { Text("Rename Playlist…", color = Ink, style = MaterialTheme.typography.bodyMedium) },
              onClick = {
                showPlaylistMenu = false
                showRenameDialog = true
              },
            )
            DropdownMenuItem(
              text = { Text("Duplicate Playlist", color = Ink, style = MaterialTheme.typography.bodyMedium) },
              onClick = {
                showPlaylistMenu = false
                onDuplicatePlaylist(activeId)
              },
            )
            DropdownMenuItem(
              text = { Text("Add Studio Reference Tracks", color = Brass, style = MaterialTheme.typography.bodyMedium) },
              onClick = {
                showPlaylistMenu = false
                onRestoreReferences()
              },
            )
            DropdownMenuItem(
              text = { Text("Clear Tracks", color = InkDim, style = MaterialTheme.typography.bodyMedium) },
              onClick = {
                showPlaylistMenu = false
                onClearActive()
              },
            )
            HorizontalDivider(color = Rule)
            DropdownMenuItem(
              text = { Text("Delete Playlist", color = Alert, style = MaterialTheme.typography.bodyMedium) },
              onClick = {
                showPlaylistMenu = false
                showDeleteConfirm = true
              },
            )
          }
        }
      }

      Spacer(Modifier.height(10.dp))

      // Full-Width Playlist Switcher (>= 48 dp touch target)
      Box(modifier = Modifier.fillMaxWidth()) {
        Row(
          modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(6.dp))
            .background(Ground)
            .border(1.dp, RuleStrong, RoundedCornerShape(6.dp))
            .clickable { showSwitcherMenu = true }
            .semantics(mergeDescendants = true) {
              contentDescription = "Switch playlist, current ${activePl?.name ?: "Queue"}"
              role = Role.DropdownList
            }
            .padding(horizontal = 12.dp, vertical = 10.dp),
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Text(
            text = activePl?.name ?: "Queue",
            style = MaterialTheme.typography.titleMedium,
            color = Ink,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
          )
          Spacer(Modifier.width(8.dp))
          Text(
            text = "${String.format("%02d", activeTracks.size)} · ${formatTime(activePl?.totalDuration ?: 0.0)}",
            style = MaterialTheme.typography.labelSmall,
            color = InkDim,
            maxLines = 1,
            softWrap = false,
          )
          Spacer(Modifier.width(6.dp))
          Icon(
            imageVector = SonoraIconArrowDown,
            contentDescription = null,
            tint = InkDim,
            modifier = Modifier.size(18.dp),
          )
        }

        DropdownMenu(
          expanded = showSwitcherMenu,
          onDismissRequest = { showSwitcherMenu = false },
          containerColor = SurfaceAlt,
        ) {
          state.playlists.forEach { pl ->
            val isPlayingPl = state.playingPlaylistId == pl.id && state.isPlaying
            val isSel = pl.id == activeId
            DropdownMenuItem(
              leadingIcon = if (isPlayingPl) {
                {
                  Icon(
                    imageVector = SonoraIconPlay,
                    contentDescription = "Playing",
                    tint = Signal,
                    modifier = Modifier.size(16.dp),
                  )
                }
              } else null,
              text = {
                Text(
                  text = "${pl.name} (${String.format("%02d", pl.tracks.size)} · ${formatTime(pl.totalDuration)})",
                  color = if (isSel) Signal else Ink,
                  fontWeight = if (isSel) FontWeight.Bold else FontWeight.Normal,
                  style = MaterialTheme.typography.bodyMedium,
                )
              },
              onClick = {
                showSwitcherMenu = false
                onSwitchPlaylist(pl.id)
              },
            )
          }
        }
      }

      Spacer(Modifier.height(10.dp))

      Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SwissPrimaryButton("+ FILES / M3U", onClick = onOpenAudioFiles, modifier = Modifier.weight(1f))
        SwissSecondaryButton(
          label = "+ FOLDER",
          onClick = { addFolderToActivePicker.launch(null) },
          accent = Brass,
          modifier = Modifier.weight(1f),
        )
      }
    }

    Spacer(Modifier.height(10.dp))

    // Search Filter + Reorder Mode Toggle
    Row(
      modifier = Modifier.fillMaxWidth(),
      verticalAlignment = Alignment.CenterVertically,
      horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      OutlinedTextField(
        value = searchQuery,
        onValueChange = { searchQuery = it },
        placeholder = {
          Text(
            "Filter tracks, artist, format…",
            color = InkMute,
            style = MaterialTheme.typography.bodyMedium,
          )
        },
        textStyle = MaterialTheme.typography.bodyMedium.copy(color = Ink),
        singleLine = true,
        shape = RoundedCornerShape(8.dp),
        trailingIcon = if (searchQuery.isNotEmpty()) {
          {
            AtelierIconButton(
              icon = SonoraIconClose,
              contentDescription = "Clear search",
              onClick = { searchQuery = "" },
              tint = InkDim,
              borderColor = null,
              iconSize = 18,
            )
          }
        } else null,
        colors = OutlinedTextFieldDefaults.colors(
          focusedBorderColor = Signal,
          unfocusedBorderColor = Rule,
          focusedContainerColor = Ground,
          unfocusedContainerColor = Ground,
          focusedTextColor = Ink,
          unfocusedTextColor = Ink,
        ),
        modifier = Modifier.weight(1f),
      )

      if (activeTracks.size > 1) {
        StableReorderToggleChip(
          label = if (reorderMode) "DONE" else "REORDER",
          reservedLabels = listOf("REORDER", "DONE"),
          selected = reorderMode,
          accent = Brass,
          onClick = {
            if (!reorderMode && searchQuery.isNotBlank()) {
              searchQuery = ""
            }
            reorderMode = !reorderMode
          },
          modifier = Modifier.widthIn(min = 92.dp),
        )
      }
    }

    if (reorderMode) {
      Spacer(Modifier.height(6.dp))
      Text(
        text = "Tap the up and down arrows on any track to reorder. Tap DONE when finished.",
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        color = Brass,
      )
    }

    Spacer(Modifier.height(10.dp))

    // ── Compact UP NEXT Queue Drawer (shown when user queues tracks) ──
    if (state.upNext.isNotEmpty()) {
      PlaylistSurfaceCard(fillColor = Surface, borderColor = RuleStrong) {
        Row(
          modifier = Modifier.fillMaxWidth(),
          verticalAlignment = Alignment.CenterVertically,
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          SwissKicker("UP NEXT · ${state.upNext.size}", color = Signal, modifier = Modifier.weight(1f))
          SwissGhostButton(label = "CLEAR", onClick = onClearUpNext)
        }
        Spacer(Modifier.height(6.dp))
        state.upNext.take(4).forEachIndexed { qi, item ->
          Row(
            modifier = Modifier
              .fillMaxWidth()
              .heightIn(min = 48.dp)
              .clip(RoundedCornerShape(6.dp))
              .clickable { onPlayUpNextAt(qi) }
              .padding(start = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Text(
              text = "#${qi + 1}",
              style = MaterialTheme.typography.labelSmall,
              fontWeight = FontWeight.Bold,
              color = Signal,
              maxLines = 1,
              softWrap = false,
              modifier = Modifier.widthIn(min = 32.dp),
            )
            Text(
              text = item.title,
              style = MaterialTheme.typography.bodyMedium,
              color = Ink,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
              modifier = Modifier.weight(1f),
            )
            AtelierIconButton(
              icon = SonoraIconClose,
              contentDescription = "Remove ${item.title} from Up Next",
              onClick = { onRemoveUpNext(qi) },
              tint = InkMute,
              borderColor = null,
              iconSize = 18,
            )
          }
        }
        if (state.upNext.size > 4) {
          Spacer(Modifier.height(6.dp))
          SwissSecondaryButton(
            label = "+${state.upNext.size - 4} MORE IN QUEUE",
            onClick = { showUpNextSheet = true },
            accent = Signal,
            modifier = Modifier.fillMaxWidth(),
          )
        }
      }
      Spacer(Modifier.height(10.dp))
    }

    if (activeTracks.isEmpty()) {
      PlaylistSurfaceCard(fillColor = Surface, borderColor = Rule) {
        Column(
          modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 18.dp),
          horizontalAlignment = Alignment.CenterHorizontally,
        ) {
          SwissKicker("PLAYLIST EMPTY", color = InkDim)
          Spacer(Modifier.height(8.dp))
          Text(
            text = "Add FLAC, DSD (DSF/DFF), WAV, ALAC, MP3, or M3U8 files from your phone storage.",
            style = MaterialTheme.typography.bodyMedium,
            color = InkMute,
          )
          Spacer(Modifier.height(14.dp))
          Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SwissPrimaryButton("+ ADD FILES", onClick = onOpenAudioFiles)
            SwissSecondaryButton("STUDIO REFERENCES", onClick = onRestoreReferences, accent = Brass)
          }
        }
      }
    } else if (filteredIndexed.isEmpty()) {
      PlaylistSurfaceCard(fillColor = Surface, borderColor = RuleStrong) {
        Column(
          modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 20.dp),
          horizontalAlignment = Alignment.CenterHorizontally,
        ) {
          SwissKicker("NO MATCHING TRACKS", color = Brass)
          Spacer(Modifier.height(8.dp))
          Text(
            text = "No tracks match \"${searchQuery.trim()}\"",
            style = MaterialTheme.typography.bodyMedium,
            color = InkDim,
          )
          Spacer(Modifier.height(14.dp))
          SwissPrimaryButton(
            label = "CLEAR FILTER",
            onClick = { searchQuery = "" },
          )
        }
      }
    } else {
      LazyColumn(
        modifier = Modifier.weight(1f),
        verticalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        itemsIndexed(filteredIndexed, key = { _, pair -> "${pair.first}_${pair.second.path}" }) { _, (origIdx, entry) ->
          val isCur = isViewingPlaying && state.currentIndex == origIdx
          var rowMenuOpen by remember { mutableStateOf(false) }

          Row(
            modifier = Modifier
              .fillMaxWidth()
              .heightIn(min = 58.dp)
              .clip(RoundedCornerShape(8.dp))
              .background(if (isCur) SurfaceAlt else Surface)
              .border(1.dp, if (isCur) Signal else Rule, RoundedCornerShape(8.dp))
              .clickable(enabled = !reorderMode) { onPlayTrack(activeId, origIdx) }
              .padding(start = 12.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Box(
              contentAlignment = Alignment.CenterStart,
              modifier = Modifier.widthIn(min = 28.dp),
            ) {
              if (isCur && state.isPlaying) {
                Icon(
                  imageVector = SonoraIconPlay,
                  contentDescription = "Playing",
                  tint = Signal,
                  modifier = Modifier.size(16.dp),
                )
              } else {
                Text(
                  text = String.format("%02d", origIdx + 1),
                  style = MaterialTheme.typography.labelSmall,
                  fontWeight = FontWeight.Bold,
                  color = if (isCur) Ink else InkMute,
                )
              }
            }
            Column(modifier = Modifier.weight(1f)) {
              Text(
                text = entry.title,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = if (isCur) FontWeight.Bold else FontWeight.Medium,
                color = if (isCur) Ink else InkDim,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
              )
              Spacer(Modifier.height(2.dp))
              Row(verticalAlignment = Alignment.CenterVertically) {
                if (entry.artist.isNotBlank()) {
                  Text(
                    text = entry.artist,
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = CleanSans,
                    fontWeight = FontWeight.Normal,
                    color = InkMute,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                  )
                  Spacer(Modifier.width(8.dp))
                }
                val badgeCol = when {
                  entry.isDsd -> Brass
                  entry.isHires -> Mint
                  else -> InkMute
                }
                Text(
                  text = entry.specCode(),
                  style = MaterialTheme.typography.labelSmall,
                  color = badgeCol,
                  maxLines = 1,
                )
              }
            }

            if (reorderMode) {
              val canMoveUp = origIdx > 0
              val canMoveDown = origIdx + 1 < activeTracks.size
              Spacer(Modifier.width(4.dp))
              AtelierIconButton(
                icon = SonoraIconArrowUp,
                contentDescription = "Move ${entry.title} up",
                onClick = { onMoveTrack(origIdx, origIdx - 1) },
                enabled = canMoveUp,
                tint = Ink,
                containerColor = if (canMoveUp) SurfaceAlt else Ground,
                borderColor = if (canMoveUp) RuleStrong else Rule,
                iconSize = 18,
              )
              Spacer(Modifier.width(4.dp))
              AtelierIconButton(
                icon = SonoraIconArrowDown,
                contentDescription = "Move ${entry.title} down",
                onClick = { onMoveTrack(origIdx, origIdx + 1) },
                enabled = canMoveDown,
                tint = Ink,
                containerColor = if (canMoveDown) SurfaceAlt else Ground,
                borderColor = if (canMoveDown) RuleStrong else Rule,
                iconSize = 18,
              )
            } else {
              Spacer(Modifier.width(4.dp))
              val queuedPos = state.upNext.indexOfFirst { it.path == entry.path }
              if (queuedPos >= 0) {
                TrackQueueBadge(
                  label = "#${queuedPos + 1}",
                  contentDescription = "Queued #${queuedPos + 1}, tap to move ${entry.title} to Play Next",
                  fillColor = Well,
                  borderColor = Signal,
                  textColor = Signal,
                  onClick = { onQueuePlayNext(activeId, origIdx) },
                )
              } else if (!isCur) {
                TrackQueueBadge(
                  label = "NEXT",
                  contentDescription = "Play ${entry.title} next",
                  fillColor = SurfaceAlt,
                  borderColor = RuleStrong,
                  textColor = InkDim,
                  onClick = { onQueuePlayNext(activeId, origIdx) },
                )
              }
              if (entry.duration > 0.0) {
                Spacer(Modifier.width(6.dp))
                Text(
                  text = formatTime(entry.duration),
                  style = MaterialTheme.typography.labelSmall,
                  color = InkMute,
                  textAlign = TextAlign.End,
                  maxLines = 1,
                  softWrap = false,
                  modifier = Modifier.widthIn(min = 44.dp),
                )
              }
              Box {
                AtelierIconButton(
                  icon = SonoraIconMore,
                  contentDescription = "More actions for ${entry.title}",
                  onClick = { rowMenuOpen = true },
                  tint = InkDim,
                  borderColor = null,
                  iconSize = 20,
                )
                DropdownMenu(
                  expanded = rowMenuOpen,
                  onDismissRequest = { rowMenuOpen = false },
                  containerColor = SurfaceAlt,
                ) {
                  DropdownMenuItem(
                    text = { Text("Play Now", color = Ink, style = MaterialTheme.typography.bodyMedium) },
                    onClick = {
                      rowMenuOpen = false
                      onPlayTrack(activeId, origIdx)
                    },
                  )
                  DropdownMenuItem(
                    text = {
                      Text(
                        "Play Next",
                        color = Signal,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                      )
                    },
                    onClick = {
                      rowMenuOpen = false
                      onQueuePlayNext(activeId, origIdx)
                    },
                  )
                  DropdownMenuItem(
                    text = { Text("Add to Up Next Queue", color = Ink, style = MaterialTheme.typography.bodyMedium) },
                    onClick = {
                      rowMenuOpen = false
                      onQueueAddUpNext(activeId, origIdx)
                    },
                  )
                  HorizontalDivider(color = Rule)
                  DropdownMenuItem(
                    text = { Text("Add to Playlist…", color = Brass, style = MaterialTheme.typography.bodyMedium) },
                    onClick = {
                      rowMenuOpen = false
                      addTrackDialogIdx = origIdx
                    },
                  )
                  DropdownMenuItem(
                    text = { Text("+ New Playlist with Track", color = Signal, style = MaterialTheme.typography.bodyMedium) },
                    onClick = {
                      rowMenuOpen = false
                      createSeedTrackIdx = origIdx
                      showCreateDialog = true
                    },
                  )
                  if (origIdx > 0) {
                    DropdownMenuItem(
                      text = { Text("Move Up", color = InkDim, style = MaterialTheme.typography.bodyMedium) },
                      onClick = {
                        rowMenuOpen = false
                        onMoveTrack(origIdx, origIdx - 1)
                      },
                    )
                  }
                  if (origIdx + 1 < activeTracks.size) {
                    DropdownMenuItem(
                      text = { Text("Move Down", color = InkDim, style = MaterialTheme.typography.bodyMedium) },
                      onClick = {
                        rowMenuOpen = false
                        onMoveTrack(origIdx, origIdx + 1)
                      },
                    )
                  }
                  HorizontalDivider(color = Rule)
                  DropdownMenuItem(
                    text = { Text("Remove from Playlist", color = Alert, style = MaterialTheme.typography.bodyMedium) },
                    onClick = {
                      rowMenuOpen = false
                      onRemoveTrack(origIdx)
                    },
                  )
                }
              }
            }
          }
        }
      }
    }
  }

  // ── Full Up Next Queue Modal Bottom Sheet ──
  if (showUpNextSheet && state.upNext.isNotEmpty()) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
      onDismissRequest = { showUpNextSheet = false },
      sheetState = sheetState,
      containerColor = Surface,
      contentColor = Ink,
      dragHandle = { BottomSheetDefaults.DragHandle(color = RuleStrong) },
    ) {
      Column(
        modifier = Modifier
          .fillMaxWidth()
          .padding(horizontal = 16.dp)
          .padding(bottom = 24.dp)
          .navigationBarsPadding(),
      ) {
        Row(
          modifier = Modifier.fillMaxWidth(),
          verticalAlignment = Alignment.CenterVertically,
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          Text(
            text = "UP NEXT QUEUE · ${state.upNext.size}",
            style = MaterialTheme.typography.titleLarge,
            color = Ink,
            modifier = Modifier.weight(1f),
          )
          SwissGhostButton(
            label = "CLEAR",
            onClick = {
              onClearUpNext()
              showUpNextSheet = false
            },
          )
          AtelierIconButton(
            icon = SonoraIconClose,
            contentDescription = "Close Up Next queue",
            onClick = { showUpNextSheet = false },
            tint = InkDim,
            borderColor = null,
          )
        }
        Spacer(Modifier.height(8.dp))
        SwissHairline()
        Spacer(Modifier.height(10.dp))
        LazyColumn(
          modifier = Modifier
            .fillMaxWidth()
            .heightIn(max = 420.dp),
          verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
          itemsIndexed(state.upNext, key = { qi, item -> "${qi}_${item.path}" }) { qi, item ->
            Row(
              modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 52.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(Ground)
                .border(1.dp, Rule, RoundedCornerShape(8.dp))
                .clickable {
                  onPlayUpNextAt(qi)
                  showUpNextSheet = false
                }
                .padding(start = 10.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Text(
                text = "#${qi + 1}",
                style = MaterialTheme.typography.labelSmall,
                fontWeight = FontWeight.Bold,
                color = Signal,
                modifier = Modifier.widthIn(min = 32.dp),
              )
              Column(modifier = Modifier.weight(1f)) {
                Text(
                  text = item.title,
                  style = MaterialTheme.typography.bodyMedium,
                  fontWeight = FontWeight.Medium,
                  color = Ink,
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                )
                if (item.artist.isNotBlank()) {
                  Text(
                    text = item.artist,
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = CleanSans,
                    fontWeight = FontWeight.Normal,
                    color = InkMute,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                  )
                }
              }
              AtelierIconButton(
                icon = SonoraIconPlay,
                contentDescription = "Play ${item.title} now",
                onClick = {
                  onPlayUpNextAt(qi)
                  showUpNextSheet = false
                },
                tint = Signal,
                borderColor = null,
                iconSize = 18,
              )
              AtelierIconButton(
                icon = SonoraIconClose,
                contentDescription = "Remove ${item.title} from Up Next",
                onClick = { onRemoveUpNext(qi) },
                tint = InkMute,
                borderColor = null,
                iconSize = 18,
              )
            }
          }
        }
      }
    }
  }

  // ── Delete Playlist Confirmation Dialog (F3) ──
  if (showDeleteConfirm) {
    val plName = activePl?.name ?: "this playlist"
    SwissConfirmDialog(
      title = "Delete Playlist?",
      message = "Permanently delete \"$plName\" (${activeTracks.size} tracks)? Audio files stored on your device will not be affected.",
      confirmLabel = "DELETE",
      destructive = true,
      onConfirm = {
        showDeleteConfirm = false
        onDeletePlaylist(activeId)
      },
      onDismiss = { showDeleteConfirm = false },
    )
  }

  // ── Create Playlist Dialog ──
  if (showCreateDialog) {
    val defaultName = "Playlist ${String.format("%02d", state.playlists.size + 1)}"
    var nameBuf by remember { mutableStateOf(defaultName) }
    var userEditedName by remember { mutableStateOf(false) }
    var copyCurrent by remember { mutableStateOf(false) }

    val pickedFolderName = remember(selectedFolderUriForNew) {
      selectedFolderUriForNew?.let { uri ->
        try {
          DocumentsContract.getTreeDocumentId(uri)
            .substringAfterLast(':')
            .substringAfterLast('/')
            .ifBlank { "Selected Folder" }
        } catch (_: Exception) {
          "Selected Folder"
        }
      }
    }
    LaunchedEffect(pickedFolderName) {
      if (pickedFolderName != null && !userEditedName) {
        nameBuf = pickedFolderName
      }
    }

    AlertDialog(
      onDismissRequest = {
        showCreateDialog = false
        selectedFolderUriForNew = null
      },
      containerColor = Surface,
      title = {
        SwissKicker(
          if (createSeedTrackIdx >= 0) "NEW PLAYLIST WITH TRACK" else "CREATE NEW PLAYLIST",
          color = Signal,
        )
      },
      text = {
        Column(
          modifier = Modifier.verticalScroll(rememberScrollState()),
          verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
          OutlinedTextField(
            value = nameBuf,
            onValueChange = {
              nameBuf = it
              userEditedName = true
            },
            singleLine = true,
            label = { Text("Playlist Name", color = InkDim) },
            colors = OutlinedTextFieldDefaults.colors(
              focusedBorderColor = Signal,
              unfocusedBorderColor = RuleStrong,
              focusedTextColor = Ink,
              unfocusedTextColor = Ink,
            ),
          )
          if (createSeedTrackIdx < 0) {
            PlaylistSurfaceCard(
              fillColor = Ground,
              borderColor = if (pickedFolderName != null) Brass else Rule,
              cornerRadius = 10.dp,
            ) {
              Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SwissKicker(
                  text = if (pickedFolderName != null) "FOLDER SELECTED" else "IMPORT FROM FOLDER",
                  color = if (pickedFolderName != null) Brass else InkMute,
                )
                Text(
                  text = pickedFolderName ?: "Optional: pick a music folder",
                  style = MaterialTheme.typography.bodyMedium,
                  color = if (pickedFolderName != null) Ink else InkMute,
                  maxLines = 2,
                  overflow = TextOverflow.Ellipsis,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                  if (pickedFolderName != null) {
                    SwissGhostButton("CLEAR", onClick = { selectedFolderUriForNew = null })
                  }
                  SwissSecondaryButton(
                    label = if (pickedFolderName != null) "CHANGE" else "SELECT FOLDER",
                    accent = Brass,
                    onClick = { pickFolderForCreateDialog.launch(null) },
                  )
                }
              }
            }
          }
          if (createSeedTrackIdx < 0 && activeTracks.isNotEmpty() && selectedFolderUriForNew == null) {
            Row(
              modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clip(RoundedCornerShape(6.dp))
                .clickable { copyCurrent = !copyCurrent }
                .semantics(mergeDescendants = true) {
                  role = Role.Checkbox
                  stateDescription = if (copyCurrent) "Checked" else "Unchecked"
                }
                .padding(horizontal = 4.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Checkbox(
                checked = copyCurrent,
                onCheckedChange = null,
                colors = CheckboxDefaults.colors(checkedColor = Signal),
              )
              Spacer(Modifier.width(12.dp))
              Text(
                "Copy tracks from current playlist",
                style = MaterialTheme.typography.bodyMedium,
                color = InkDim,
              )
            }
          }
        }
      },
      confirmButton = {
        SwissPrimaryButton("CREATE", onClick = {
          val folderUri = selectedFolderUriForNew
          if (folderUri != null && createSeedTrackIdx < 0) {
            onImportAudioFolder(folderUri, nameBuf.ifBlank { pickedFolderName ?: defaultName })
          } else {
            onCreatePlaylist(nameBuf, copyCurrent, createSeedTrackIdx)
          }
          selectedFolderUriForNew = null
          showCreateDialog = false
        })
      },
      dismissButton = {
        SwissGhostButton("CANCEL", onClick = {
          selectedFolderUriForNew = null
          showCreateDialog = false
        })
      },
    )
  }

  // ── Rename Playlist Dialog ──
  if (showRenameDialog) {
    var nameBuf by remember(activePl?.name) { mutableStateOf(activePl?.name ?: "") }
    AlertDialog(
      onDismissRequest = { showRenameDialog = false },
      containerColor = Surface,
      title = { SwissKicker("RENAME PLAYLIST", color = Brass) },
      text = {
        OutlinedTextField(
          value = nameBuf,
          onValueChange = { nameBuf = it },
          singleLine = true,
          label = { Text("New Name", color = InkDim) },
          colors = OutlinedTextFieldDefaults.colors(
            focusedBorderColor = Signal,
            unfocusedBorderColor = RuleStrong,
            focusedTextColor = Ink,
            unfocusedTextColor = Ink,
          ),
        )
      },
      confirmButton = {
        SwissPrimaryButton("RENAME", onClick = {
          onRenamePlaylist(activeId, nameBuf)
          showRenameDialog = false
        })
      },
      dismissButton = {
        SwissGhostButton("CANCEL", onClick = { showRenameDialog = false })
      },
    )
  }

  // ── Add Track to Existing Playlist Dialog (scrollable for F14) ──
  addTrackDialogIdx?.let { srcIdx ->
    AlertDialog(
      onDismissRequest = { addTrackDialogIdx = null },
      containerColor = Surface,
      title = { SwissKicker("ADD TRACK TO PLAYLIST", color = Brass) },
      text = {
        LazyColumn(
          modifier = Modifier
            .fillMaxWidth()
            .heightIn(max = 360.dp),
          verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
          items(state.playlists, key = { it.id }) { pl ->
            Row(
              modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(SurfaceAlt)
                .border(1.dp, Rule, RoundedCornerShape(8.dp))
                .clickable {
                  onAddTrackToPlaylist(pl.id, srcIdx)
                  addTrackDialogIdx = null
                }
                .padding(horizontal = 12.dp, vertical = 10.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Text(
                text = pl.name,
                color = Ink,
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
              )
              Spacer(Modifier.width(8.dp))
              Text(
                text = "${pl.tracks.size}",
                style = MaterialTheme.typography.labelSmall,
                color = InkMute,
              )
            }
          }
        }
      },
      confirmButton = {},
      dismissButton = { SwissGhostButton("CLOSE", onClick = { addTrackDialogIdx = null }) },
    )
  }
}

@Composable
private fun PlaylistSurfaceCard(
  fillColor: Color = Surface,
  borderColor: Color = Rule,
  cornerRadius: Dp = 12.dp,
  content: @Composable ColumnScope.() -> Unit,
) {
  Column(
    modifier = Modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(cornerRadius))
      .background(fillColor)
      .border(1.dp, borderColor, RoundedCornerShape(cornerRadius))
      .padding(12.dp),
    content = content,
  )
}

@Composable
private fun StableReorderToggleChip(
  label: String,
  reservedLabels: List<String>,
  selected: Boolean,
  accent: Color,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
) {
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    interactionSource = interactionSource,
    shape = RoundedCornerShape(6.dp),
    color = if (selected) SurfaceAlt else Ground,
    border = BorderStroke(1.dp, if (selected) accent else Rule),
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .semantics {
        this.selected = selected
        role = Role.Button
      },
  ) {
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
      reservedLabels.forEach { sample ->
        Text(
          text = sample,
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          maxLines = 1,
          softWrap = false,
          modifier = Modifier
            .alpha(0f)
            .clearAndSetSemantics {},
        )
      }
      Text(
        text = label,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
        color = if (selected) accent else InkDim,
        textAlign = TextAlign.Center,
        maxLines = 1,
        softWrap = false,
        overflow = TextOverflow.Ellipsis,
      )
    }
  }
}

@Composable
private fun TrackQueueBadge(
  label: String,
  contentDescription: String,
  fillColor: Color,
  borderColor: Color,
  textColor: Color,
  onClick: () -> Unit,
) {
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    interactionSource = interactionSource,
    shape = RoundedCornerShape(6.dp),
    color = Color.Transparent,
    modifier = Modifier
      .sizeIn(minWidth = 56.dp, minHeight = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .semantics(mergeDescendants = true) {
        this.contentDescription = contentDescription
        role = Role.Button
      },
  ) {
    Box(contentAlignment = Alignment.Center) {
      Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
          .widthIn(min = 56.dp)
          .clip(RoundedCornerShape(6.dp))
          .background(fillColor)
          .border(1.dp, borderColor, RoundedCornerShape(6.dp))
          .padding(horizontal = 8.dp, vertical = 4.dp),
      ) {
        Text(
          text = "NEXT",
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          maxLines = 1,
          softWrap = false,
          modifier = Modifier
            .alpha(0f)
            .clearAndSetSemantics {},
        )
        Text(
          text = label,
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          color = textColor,
          textAlign = TextAlign.Center,
          maxLines = 1,
          softWrap = false,
        )
      }
    }
  }
}
