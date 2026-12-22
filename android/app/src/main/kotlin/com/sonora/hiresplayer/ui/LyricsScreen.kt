package com.sonora.hiresplayer.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.sonora.hiresplayer.*
import com.sonora.hiresplayer.ui.theme.*

private val LRC_PREFIX_REGEX = Regex("^\\[\\d{1,2}:\\d{2}(?:\\.\\d{1,3})?\\]\\s*")

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LyricsScreen(
  state: SonoraState,
  fetchingOnline: Boolean,
  onUploadLyricsFile: () -> Unit,
  onFetchOnlineLyrics: () -> Unit,
  onSaveLyricsText: (String) -> Unit,
  onSetOffsetMs: (Long) -> Unit,
  onSeek: (Double) -> Unit,
  onUpdateFontSize: (Float) -> Unit,
  onToggleAutoScroll: () -> Unit,
) {
  var editing by remember { mutableStateOf(false) }
  var originalEditText by remember { mutableStateOf("") }
  var editBuf by remember { mutableStateOf(TextFieldValue("")) }
  var showDiscardConfirm by remember { mutableStateOf(false) }

  val lyrics = state.lyrics
  val listState = rememberLazyListState()
  val plainListState = rememberLazyListState()

  val activeLine = remember(lyrics, state.position, state.lyricsOffsetMs) {
    lyrics?.activeLineIndex(state.position, state.lyricsOffsetMs) ?: -1
  }

  val hasUnsavedChanges = editing && editBuf.text != originalEditText

  fun requestCloseEditor() {
    if (hasUnsavedChanges) {
      showDiscardConfirm = true
    } else {
      editing = false
    }
  }

  BackHandler(enabled = editing) {
    requestCloseEditor()
  }

  LaunchedEffect(state.trackInfo?.filePath, lyrics) {
    listState.scrollToItem(0)
    plainListState.scrollToItem(0)
  }

  LaunchedEffect(activeLine, state.config.lyricsAutoScroll) {
    if (state.config.lyricsAutoScroll && activeLine >= 0 && !editing) {
      val target = (activeLine - 2).coerceAtLeast(0)
      listState.animateScrollToItem(target)
    }
  }

  Column(
    modifier = Modifier
      .fillMaxSize()
      .padding(horizontal = 16.dp, vertical = 12.dp),
  ) {
    // ── Lyrics Studio Controls Header ──
    LyricsSurfaceCard(fillColor = Surface, borderColor = Rule) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        SwissKicker("LYRICS / TRANSCRIPT", color = Brass, modifier = Modifier.weight(1f))
        if (lyrics != null) {
          Text(
            text = lyrics.source.uppercase(),
            style = MaterialTheme.typography.labelSmall,
            color = InkMute,
            maxLines = 1,
          )
        }
      }
      Spacer(Modifier.height(10.dp))
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        UploadLyricsPrimaryButton(
          label = "UPLOAD .LRC/.SRT/.TXT",
          onClick = onUploadLyricsFile,
        )
        StableSecondaryButton(
          label = if (fetchingOnline) "SEARCHING…" else "FETCH ONLINE",
          reservedLabels = listOf("FETCH ONLINE", "SEARCHING…"),
          onClick = { if (!fetchingOnline) onFetchOnlineLyrics() },
          enabled = !fetchingOnline,
          accent = Brass,
          modifier = Modifier.widthIn(min = 136.dp),
        )
        StableSecondaryButton(
          label = if (editing) "CLOSE EDITOR" else "EDIT / STAMP",
          reservedLabels = listOf("EDIT / STAMP", "CLOSE EDITOR"),
          onClick = {
            if (!editing) {
              val raw = lyrics?.rawText ?: ""
              originalEditText = raw
              editBuf = TextFieldValue(raw, TextRange(0))
              editing = true
            } else {
              requestCloseEditor()
            }
          },
          modifier = Modifier.widthIn(min = 136.dp),
        )
      }

      Spacer(Modifier.height(10.dp))
      SwissHairline()
      Spacer(Modifier.height(8.dp))

      // Sync Offset + Typography Size Controls (>= 48 dp touch targets, wraps cleanly at large font scale)
      FlowRow(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        Row(
          verticalAlignment = Alignment.CenterVertically,
          horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
          SwissGhostButton(
            label = "-0.5s",
            onClick = { onSetOffsetMs(state.lyricsOffsetMs - 500) },
            modifier = Modifier.widthIn(min = 56.dp),
          )
          Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
              .widthIn(min = 54.dp)
              .padding(horizontal = 4.dp),
          ) {
            Text(
              text = "-10.5s",
              style = MaterialTheme.typography.labelMedium,
              maxLines = 1,
              softWrap = false,
              modifier = Modifier
                .alpha(0f)
                .clearAndSetSemantics {},
            )
            Text(
              text = String.format("%+.1fs", state.lyricsOffsetMs / 1000.0),
              style = MaterialTheme.typography.labelMedium,
              color = if (state.lyricsOffsetMs != 0L) Signal else InkDim,
              textAlign = TextAlign.Center,
              maxLines = 1,
              softWrap = false,
            )
          }
          SwissGhostButton(
            label = "+0.5s",
            onClick = { onSetOffsetMs(state.lyricsOffsetMs + 500) },
            modifier = Modifier.widthIn(min = 56.dp),
          )
        }

        Row(
          verticalAlignment = Alignment.CenterVertically,
          horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
          SwissGhostButton(
            label = "A-",
            onClick = { onUpdateFontSize((state.config.lyricsFontSize - 2f).coerceAtLeast(12f)) },
            modifier = Modifier.widthIn(min = 48.dp),
          )
          SwissGhostButton(
            label = "A+",
            onClick = { onUpdateFontSize((state.config.lyricsFontSize + 2f).coerceAtMost(28f)) },
            modifier = Modifier.widthIn(min = 48.dp),
          )
          SwissToggleChip(
            label = "SYNC",
            selected = state.config.lyricsAutoScroll,
            accent = Mint,
            onClick = onToggleAutoScroll,
          )
        }
      }
    }

    Spacer(Modifier.height(12.dp))

    if (editing) {
      // ── Inline LRC / Lyrics Editor with Cursor-Aware Line-by-Line Timestamp Stamper ──
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        SwissSecondaryButton(
          label = "+ STAMP [${formatLrcStamp(state.position)}]",
          onClick = {
            editBuf = stampCurrentLineAndAdvance(editBuf, formatLrcStamp(state.position))
          },
          accent = Brass,
          modifier = Modifier.weight(1f),
        )
        SwissPrimaryButton(
          label = "SAVE LYRICS",
          onClick = {
            onSaveLyricsText(editBuf.text)
            originalEditText = editBuf.text
            editing = false
          },
        )
      }
      Spacer(Modifier.height(6.dp))
      Text(
        text = "Tap + STAMP to insert the current timestamp at the cursor line and jump to the next line.",
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkMute,
      )
      Spacer(Modifier.height(8.dp))
      OutlinedTextField(
        value = editBuf,
        onValueChange = { editBuf = it },
        textStyle = MaterialTheme.typography.bodyMedium.copy(color = Ink, fontFamily = TechnicalMono),
        shape = RoundedCornerShape(12.dp),
        placeholder = {
          Text(
            "Paste lyrics or LRC lines like [00:12.50] First line…",
            color = InkMute,
            style = MaterialTheme.typography.bodyMedium,
          )
        },
        colors = OutlinedTextFieldDefaults.colors(
          focusedBorderColor = Signal,
          unfocusedBorderColor = Rule,
          focusedContainerColor = Ground,
          unfocusedContainerColor = Ground,
          focusedTextColor = Ink,
          unfocusedTextColor = Ink,
        ),
        modifier = Modifier
          .fillMaxWidth()
          .weight(1f),
      )
    } else if (lyrics == null || (!lyrics.isSynced && lyrics.plainLines.isEmpty())) {
      LyricsSurfaceCard(fillColor = Surface, borderColor = Rule) {
        Column(
          modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 24.dp),
          horizontalAlignment = Alignment.CenterHorizontally,
        ) {
          SwissKicker("NO LYRICS LOADED", color = InkDim)
          Spacer(Modifier.height(8.dp))
          Text(
            text = "Upload an .lrc, .srt, .vtt, or .txt lyrics file, fetch synchronized lyrics from LRCLIB, or paste and timestamp your own.",
            style = MaterialTheme.typography.bodyMedium,
            color = InkMute,
          )
          Spacer(Modifier.height(16.dp))
          FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
          ) {
            UploadLyricsPrimaryButton(
              label = "UPLOAD FILE",
              onClick = onUploadLyricsFile,
            )
            StableSecondaryButton(
              label = if (fetchingOnline) "SEARCHING…" else "FETCH ONLINE",
              reservedLabels = listOf("FETCH ONLINE", "SEARCHING…"),
              onClick = { if (!fetchingOnline) onFetchOnlineLyrics() },
              enabled = !fetchingOnline,
              accent = Brass,
              modifier = Modifier.widthIn(min = 136.dp),
            )
          }
        }
      }
    } else if (lyrics.isSynced) {
      val fontSp = state.config.lyricsFontSize.coerceIn(12f, 28f).sp
      LazyColumn(
        state = listState,
        modifier = Modifier
          .fillMaxWidth()
          .weight(1f)
          .clip(RoundedCornerShape(12.dp))
          .background(Surface)
          .border(1.dp, Rule, RoundedCornerShape(12.dp)),
        contentPadding = PaddingValues(8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        itemsIndexed(lyrics.syncedLines) { idx, line ->
          val isCurrent = idx == activeLine
          Row(
            modifier = Modifier
              .fillMaxWidth()
              .heightIn(min = 48.dp)
              .clip(RoundedCornerShape(8.dp))
              .background(if (isCurrent) SurfaceAlt else Color.Transparent)
              .border(
                width = 1.dp,
                color = if (isCurrent) Signal else Color.Transparent,
                shape = RoundedCornerShape(8.dp),
              )
              .clickable { onSeek(line.timeSecs) }
              .semantics(mergeDescendants = true) {
                contentDescription = "Seek to ${formatTime(line.timeSecs)}: ${line.text.ifBlank { "instrumental" }}"
                role = Role.Button
              }
              .padding(horizontal = 10.dp, vertical = 10.dp),
            verticalAlignment = Alignment.Top,
          ) {
            Text(
              text = formatTime(line.timeSecs),
              style = MaterialTheme.typography.labelSmall,
              color = if (isCurrent) Signal else InkMute,
              textAlign = TextAlign.End,
              maxLines = 1,
              softWrap = false,
              modifier = Modifier
                .widthIn(min = 44.dp)
                .padding(top = 3.dp),
            )
            Spacer(Modifier.width(10.dp))
            Text(
              text = line.text.ifBlank { "· · ·" },
              fontFamily = if (isCurrent) EditorialSerif else CleanSans,
              fontSize = if (isCurrent) (state.config.lyricsFontSize + 2f).coerceAtMost(30f).sp else fontSp,
              fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Normal,
              color = if (isCurrent) Ink else InkDim,
              lineHeight = (state.config.lyricsFontSize + 8f).sp,
            )
          }
        }
      }
    } else {
      val fontSp = state.config.lyricsFontSize.coerceIn(12f, 28f).sp
      LazyColumn(
        state = plainListState,
        modifier = Modifier
          .fillMaxWidth()
          .weight(1f)
          .clip(RoundedCornerShape(12.dp))
          .background(Surface)
          .border(1.dp, Rule, RoundedCornerShape(12.dp)),
        contentPadding = PaddingValues(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        itemsIndexed(lyrics.plainLines) { _, line ->
          Text(
            text = line,
            fontFamily = CleanSans,
            fontSize = fontSp,
            color = InkDim,
            lineHeight = (state.config.lyricsFontSize + 7f).sp,
          )
        }
      }
    }
  }

  if (showDiscardConfirm) {
    SwissConfirmDialog(
      title = "Discard Unsaved Lyrics?",
      message = "You have unsaved edits in the lyrics editor. Discard your changes and exit?",
      confirmLabel = "DISCARD",
      destructive = true,
      onConfirm = {
        showDiscardConfirm = false
        editing = false
      },
      onDismiss = { showDiscardConfirm = false },
    )
  }
}

@Composable
private fun LyricsSurfaceCard(
  fillColor: Color = Surface,
  borderColor: Color = Rule,
  content: @Composable ColumnScope.() -> Unit,
) {
  Column(
    modifier = Modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(12.dp))
      .background(fillColor)
      .border(1.dp, borderColor, RoundedCornerShape(12.dp))
      .padding(12.dp),
    content = content,
  )
}

@Composable
private fun StableSecondaryButton(
  label: String,
  reservedLabels: List<String>,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  accent: Color? = null,
  enabled: Boolean = true,
) {
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    enabled = enabled,
    interactionSource = interactionSource,
    shape = RoundedCornerShape(6.dp),
    color = SurfaceAlt,
    border = BorderStroke(1.dp, accent ?: RuleStrong),
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = enabled, interactionSource = interactionSource),
  ) {
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
      reservedLabels.forEach { sample ->
        Text(
          text = sample,
          style = MaterialTheme.typography.labelMedium,
          fontWeight = FontWeight.SemiBold,
          maxLines = 1,
          softWrap = false,
          modifier = Modifier
            .alpha(0f)
            .clearAndSetSemantics {},
        )
      }
      Text(
        text = label,
        style = MaterialTheme.typography.labelMedium,
        fontWeight = FontWeight.SemiBold,
        color = accent ?: Ink,
        textAlign = TextAlign.Center,
        maxLines = 1,
        softWrap = false,
        overflow = TextOverflow.Ellipsis,
      )
    }
  }
}

@Composable
private fun UploadLyricsPrimaryButton(
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
) {
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    interactionSource = interactionSource,
    shape = RoundedCornerShape(6.dp),
    color = Signal,
    border = BorderStroke(1.dp, Signal),
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource),
  ) {
    Row(
      verticalAlignment = Alignment.CenterVertically,
      horizontalArrangement = Arrangement.spacedBy(6.dp),
      modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
    ) {
      Icon(
        imageVector = SonoraIconArrowUp,
        contentDescription = "Upload",
        tint = OnSignal,
        modifier = Modifier.size(16.dp),
      )
      Text(
        text = label,
        style = MaterialTheme.typography.labelLarge,
        color = OnSignal,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
      )
    }
  }
}

private fun stampCurrentLineAndAdvance(value: TextFieldValue, stampTag: String): TextFieldValue {
  val text = value.text
  val stamp = "[$stampTag] "
  if (text.isEmpty()) {
    return TextFieldValue(text = stamp, selection = TextRange(stamp.length))
  }

  val cursor = value.selection.start.coerceIn(0, text.length)
  val lineStart = if (cursor == 0) {
    0
  } else {
    val prevNl = text.lastIndexOf('\n', cursor - 1)
    if (prevNl < 0) 0 else prevNl + 1
  }
  val nextNl = text.indexOf('\n', lineStart)
  val lineEnd = if (nextNl < 0) text.length else nextNl
  val currentLine = text.substring(lineStart, lineEnd)

  val stampedLine = if (LRC_PREFIX_REGEX.containsMatchIn(currentLine)) {
    currentLine.replaceFirst(LRC_PREFIX_REGEX, stamp)
  } else {
    stamp + currentLine
  }

  val updatedText = buildString(text.length + stamp.length) {
    append(text, 0, lineStart)
    append(stampedLine)
    append(text, lineEnd, text.length)
  }

  val newLineEnd = lineStart + stampedLine.length
  val nextCursor = if (newLineEnd < updatedText.length && updatedText[newLineEnd] == '\n') {
    newLineEnd + 1
  } else {
    newLineEnd
  }

  return TextFieldValue(text = updatedText, selection = TextRange(nextCursor))
}

private fun formatLrcStamp(secs: Double): String {
  val totalMs = (secs.coerceAtLeast(0.0) * 1000.0).toLong()
  val m = totalMs / 60_000
  val s = (totalMs % 60_000) / 1000
  val cs = (totalMs % 1000) / 10
  return String.format("%02d:%02d.%02d", m, s, cs)
}
