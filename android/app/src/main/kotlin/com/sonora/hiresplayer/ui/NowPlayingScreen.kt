package com.sonora.hiresplayer.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.sonora.hiresplayer.*
import com.sonora.hiresplayer.ui.theme.*
import kotlin.math.log10

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NowPlayingScreen(
  state: SonoraState,
  visualizer: FloatArray,
  coverBitmap: ImageBitmap?,
  onTogglePlayPause: () -> Unit,
  onStop: () -> Unit,
  onPrev: () -> Unit,
  onNext: () -> Unit,
  onSeek: (Double) -> Unit,
  onToggleShuffle: () -> Unit,
  onCycleRepeat: () -> Unit,
  onSetVolume: (Float) -> Unit,
  onToggleMute: () -> Unit,
  onCycleAutoVolume: () -> Unit,
  onOpenFiles: () -> Unit,
  onRestoreReferences: () -> Unit,
  onJumpToDsp: () -> Unit,
  onJumpToEq: () -> Unit,
) {
  val scroll = rememberScrollState()
  val info = state.trackInfo
  var studioTab by rememberSaveable { mutableIntStateOf(0) }

  Column(
    modifier = Modifier
      .fillMaxSize()
      .verticalScroll(scroll)
      .padding(horizontal = 16.dp, vertical = 12.dp),
    verticalArrangement = Arrangement.spacedBy(14.dp),
  ) {
    if (info == null) {
      SwissModuleCard(index = "00", title = "SONORA HI-RES AUDIO CONSOLE") {
        Text(
          text = "Open local audio files or restore the studio reference catalog.",
          style = MaterialTheme.typography.headlineSmall,
          color = Ink,
        )
        Spacer(Modifier.height(10.dp))
        Text(
          text = "Bit-exact PCM · Native DSD64–512 (DSF/DFF) · 64-bit Sinc Upsampler · Loudness Normalization",
          style = MaterialTheme.typography.bodyMedium,
          color = Mint,
        )
        Spacer(Modifier.height(16.dp))
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          SwissPrimaryButton("+ ADD MUSIC FILES", onClick = onOpenFiles)
          SwissSecondaryButton("RESTORE STUDIO REFERENCES", onClick = onRestoreReferences, accent = Brass)
        }
      }
      return
    }

    // ── Single-Viewport Hero Deck: Artwork + Metadata + Patchbay + Scrub + Transport ──
    Column(
      modifier = Modifier
        .fillMaxWidth()
        .clip(RoundedCornerShape(12.dp))
        .background(Surface)
        .border(1.dp, Rule, RoundedCornerShape(12.dp))
        .padding(14.dp),
    ) {
      // Compact Responsive Cover Plate (172 dp fits artwork + transport dial above the fold on phones)
      val coverShape = RoundedCornerShape(8.dp)
      val coverEdgeOutline = if (isAtelierDark) {
        Color.White.copy(alpha = 0.10f)
      } else {
        Color.Black.copy(alpha = 0.10f)
      }
      Box(
        modifier = Modifier
          .fillMaxWidth()
          .wrapContentWidth(Alignment.CenterHorizontally)
          .size(172.dp)
          .clip(coverShape)
          .background(Well)
          .then(if (coverBitmap == null) Modifier.border(1.dp, RuleStrong, coverShape) else Modifier),
        contentAlignment = Alignment.Center,
      ) {
        if (coverBitmap != null) {
          Image(
            bitmap = coverBitmap,
            contentDescription = "Album artwork for ${info.title}",
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
          )
          // Crisp inward neutral 1 dp edge outline so light/dark covers never blend into chassis
          Box(
            modifier = Modifier
              .fillMaxSize()
              .border(1.dp, coverEdgeOutline, coverShape),
          )
        } else {
          Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
              text = info.format.ifBlank { "PCM" },
              fontFamily = TechnicalMono,
              fontSize = 20.sp,
              fontWeight = FontWeight.Bold,
              color = Brass,
            )
            Spacer(Modifier.height(4.dp))
            Text(
              text = formatRate(info.sampleRate),
              style = MaterialTheme.typography.labelMedium,
              color = InkMute,
            )
          }
        }
      }

      Spacer(Modifier.height(10.dp))

      // Concise Certification Stamp Row (max 3 primary stamps)
      val primaryStamps = buildList {
        if (info.isDsd) {
          add(Triple(info.codec, Brass, Brass))
        } else if (info.isHires) {
          add(Triple("HI-RES MASTER", Brass, Brass))
        }
        if (state.signalPath.bitPerfect) {
          add(Triple("BIT-PERFECT", Mint, Mint))
        } else if (state.upsampled) {
          add(Triple("UP ${formatRate(state.outputSampleRate)}", Signal, Signal))
        }
        if (info.channels > 2) {
          add(Triple(info.channelLayout, Ink, RuleStrong))
        } else if (state.downmixed) {
          add(Triple("${state.sourceChannels} TO ${state.outputChannels}CH", InkDim, RuleStrong))
        } else if (info.isDemo) {
          add(Triple("STUDIO REF", Brass, RuleStrong))
        }
      }.take(3)

      if (primaryStamps.isNotEmpty()) {
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(6.dp),
          verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
          primaryStamps.forEach { (lbl, textCol, borderCol) ->
            SwissStampTag(lbl, textCol, borderCol)
          }
        }
        Spacer(Modifier.height(8.dp))
      }

      // Editorial Serif Track Title / Artist / Album
      Text(
        text = info.title,
        style = MaterialTheme.typography.headlineSmall.copy(fontSize = 22.sp, lineHeight = 27.sp),
        color = Ink,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
      )
      if (info.artist.isNotBlank()) {
        Spacer(Modifier.height(2.dp))
        Text(
          text = info.artist,
          style = MaterialTheme.typography.titleMedium.copy(fontFamily = EditorialSerif, fontWeight = FontWeight.Normal),
          color = InkDim,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }
      if (info.album.isNotBlank()) {
        Spacer(Modifier.height(2.dp))
        Text(
          text = info.album.uppercase(),
          style = MaterialTheme.typography.labelSmall,
          color = InkMute,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }

      Spacer(Modifier.height(10.dp))

      // ── Atelier R1 3-Row Studio Patchbay (IN / tappable DSP / OUT) ──
      val inDepth = if (info.isDsd) "1-bit DSD" else "${info.bitDepth}-bit PCM"
      val inSummary = "${info.format} · ${formatRate(info.sampleRate)} / $inDepth · ${info.channels}CH"

      val dspParts = buildList {
        if (state.upsampled) add("Upsampler ${formatRate(state.outputSampleRate)}")
        if (state.config.eqEnabled) add("EQ ${state.config.eqPresetName}")
        if (state.config.autoVolMode != "Off" && state.autoVolume.active) {
          add(String.format("AutoVol %+.1f dB", state.autoVolume.appliedGainDb))
        }
        if (state.upmixed) add("Upmix ${state.sourceChannels}→${state.activeChannels}CH")
        if (state.downmixed) add("Matrix ${state.activeChannels}→${state.outputChannels}CH")
      }
      val dspSummary = if (dspParts.isEmpty()) {
        if (state.signalPath.bitPerfect) "Bit-Perfect Direct" else "Direct Bypass"
      } else {
        dspParts.joinToString(" · ")
      }
      val outSummary = "${formatRate(state.outputSampleRate)} / 32-bit float · ${state.outputChannels}CH"
      val routesToEq = (state.config.eqEnabled || state.config.upmixMode != "Off") &&
        !state.upsampled && state.config.upsampleMode == "Bypass"
      val dspDestLabel = if (routesToEq) "MIX/EQ" else "DSP"
      val dspDestDescription = if (routesToEq) "Mix and Equalizer screen" else "DSP settings screen"
      val jumpTargetForDspRow = {
        if (routesToEq) onJumpToEq() else onJumpToDsp()
      }

      Column(
        modifier = Modifier
          .fillMaxWidth()
          .clip(RoundedCornerShape(8.dp))
          .background(Well)
          .border(1.dp, Rule, RoundedCornerShape(8.dp))
          .padding(4.dp),
      ) {
        PatchbayRow(label = "IN", value = inSummary, valueColor = Ink)
        Spacer(Modifier.height(2.dp))
        Row(
          modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(SurfaceAlt.copy(alpha = 0.65f))
            .border(1.dp, Rule, RoundedCornerShape(4.dp))
            .clickable(onClick = jumpTargetForDspRow)
            .padding(horizontal = 8.dp, vertical = 6.dp)
            .semantics(mergeDescendants = true) {
              contentDescription = "DSP signal path: $dspSummary. Tap to open $dspDestDescription"
              role = Role.Button
            },
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Text(
            text = "DSP",
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.Bold,
            color = Signal,
            modifier = Modifier.width(34.dp),
          )
          Text(
            text = dspSummary,
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.SemiBold,
            color = if (dspParts.isNotEmpty() || state.signalPath.bitPerfect) Mint else InkDim,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
          )
          Spacer(Modifier.width(4.dp))
          Text(
            text = dspDestLabel,
            style = MaterialTheme.typography.labelSmall,
            color = InkMute,
          )
          Icon(
            imageVector = SonoraIconChevronRight,
            contentDescription = null,
            tint = InkMute,
            modifier = Modifier.size(16.dp),
          )
        }
        Spacer(Modifier.height(2.dp))
        PatchbayRow(label = "OUT", value = outSummary, valueColor = Ink)
      }

      Spacer(Modifier.height(6.dp))

      // Precision Scrub Rail (48 dp touch target with ProgressBarRangeInfo semantics)
      SwissScrubBar(
        position = state.position,
        duration = state.duration,
        onSeek = onSeek,
      )
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
      ) {
        Text(formatTime(state.position), style = MaterialTheme.typography.labelSmall, color = Ink)
        Text(formatTime(state.duration), style = MaterialTheme.typography.labelSmall, color = InkMute)
      }

      Spacer(Modifier.height(8.dp))

      // Atelier R1 Variant D Tactile Hardware Transport Dock
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
      ) {
        AtelierTransportChip(
          label = "SHUF",
          onClick = onToggleShuffle,
          activeAccent = if (state.config.shuffle) Brass else null,
          modifier = Modifier.widthIn(min = 78.dp),
          contentDescription = "Shuffle playback",
          stateDescription = if (state.config.shuffle) "On" else "Off",
        )
        AtelierIconButton(
          icon = SonoraIconPrev,
          contentDescription = "Previous track",
          onClick = onPrev,
          tint = Ink,
          containerColor = Ground,
          borderColor = Rule,
        )
        AtelierPlayDialButton(
          isPlaying = state.isPlaying,
          onClick = onTogglePlayPause,
        )
        AtelierIconButton(
          icon = SonoraIconNext,
          contentDescription = "Next track",
          onClick = onNext,
          tint = Ink,
          containerColor = Ground,
          borderColor = Rule,
        )
        val (repLbl, repAccent, repStateDesc) = when (state.config.repeatMode) {
          "One" -> Triple("RPT ONE", Brass, "Repeat track continuously")
          "Once" -> Triple("RPT 1", Mint, "Repeat track once")
          "All" -> Triple("RPT ALL", Brass, "Repeat playlist")
          else -> Triple("RPT OFF", null, "Off")
        }
        AtelierTransportChip(
          label = repLbl,
          onClick = onCycleRepeat,
          activeAccent = repAccent,
          modifier = Modifier.widthIn(min = 78.dp),
          contentDescription = "Repeat mode",
          stateDescription = repStateDesc,
        )
      }

      Spacer(Modifier.height(10.dp))
      SwissHairline()
      Spacer(Modifier.height(8.dp))

      // Master Volume Row
      val isMutedOrZero = state.muted || state.config.volume <= 0.001f
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        AtelierIconButton(
          icon = if (isMutedOrZero) SonoraIconVolumeMute else SonoraIconVolume,
          contentDescription = if (state.muted) "Unmute audio" else "Mute audio",
          onClick = onToggleMute,
          tint = if (state.muted) Alert else Ink,
          containerColor = if (state.muted) SurfaceAlt else Color.Transparent,
          borderColor = if (state.muted) Alert else Rule,
        )
        Spacer(Modifier.width(8.dp))
        SwissSlider(
          value = state.config.volume,
          onValueChange = onSetVolume,
          valueRange = 0f..1f,
          contentDescription = "Master volume",
          modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        val volText = if (isMutedOrZero) {
          "-∞ dB"
        } else {
          String.format("%+.1f dB", 20f * log10(state.config.volume))
        }
        Text(
          text = volText,
          style = MaterialTheme.typography.labelSmall,
          textAlign = TextAlign.End,
          color = if (state.muted) Alert else InkDim,
          maxLines = 1,
          softWrap = false,
          modifier = Modifier.widthIn(min = 60.dp),
        )
      }

      Spacer(Modifier.height(8.dp))

      // Compact Action Row: Single Auto Vol Toggle + Stop (no duplicate DSP chip wall)
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        val avMode = state.config.autoVolMode
        val avAccent = when (avMode) {
          "Song" -> Mint
          "Album" -> Brass
          else -> null
        }
        val avText = when (avMode) {
          "Off" -> "AUTO VOL · OFF"
          else -> {
            val av = state.autoVolume
            when {
              av.analyzing -> "AUTO VOL · ${avMode.uppercase()} (SCAN)"
              av.active -> String.format("AUTO VOL · %s (%+.1f dB)", avMode.uppercase(), av.appliedGainDb)
              else -> "AUTO VOL · ${avMode.uppercase()}"
            }
          }
        }
        SwissSecondaryButton(
          label = avText,
          onClick = onCycleAutoVolume,
          accent = avAccent,
          modifier = Modifier.weight(1f),
        )

        Surface(
          onClick = onStop,
          shape = RoundedCornerShape(8.dp),
          color = Color.Transparent,
          border = BorderStroke(1.dp, Rule),
          modifier = Modifier
            .heightIn(min = 48.dp)
            .semantics {
              contentDescription = "Stop playback"
              role = Role.Button
            },
        ) {
          Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
          ) {
            Icon(
              imageVector = SonoraIconStop,
              contentDescription = null,
              tint = InkDim,
              modifier = Modifier.size(16.dp),
            )
            Text(
              text = "STOP",
              style = MaterialTheme.typography.labelSmall,
              fontWeight = FontWeight.SemiBold,
              color = InkDim,
              maxLines = 1,
            )
          }
        }
      }
    }

    // ── Tabbed Studio Instrumentation Deck (SPECTRUM | METERS | SIGNAL) ──
    Column(
      modifier = Modifier
        .fillMaxWidth()
        .clip(RoundedCornerShape(12.dp))
        .background(Surface)
        .border(1.dp, Rule, RoundedCornerShape(12.dp))
        .padding(14.dp),
      verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
      SwissSegmentedBar(
        options = listOf("SPECTRUM", "METERS", "SIGNAL"),
        selectedIndex = studioTab,
        onSelect = { studioTab = it },
      )

      when (studioTab) {
        0 -> {
          SpectrumAnalyzerCanvas(visualizer = visualizer)
        }

        1 -> {
          val chCount = state.activeChannels.coerceIn(1, 8)
          val chLabels = state.activeChannelLabels
          val layoutName = when (chCount) {
            1 -> "MONO (1.0)"
            2 -> "STEREO (2.0)"
            4 -> "QUAD (4.0)"
            6 -> "SURROUND (5.1)"
            8 -> "SURROUND (7.1)"
            else -> "${chCount}CH"
          } + if (state.upmixed) " · UPMIXED" else ""

          val metersIdle = remember(visualizer, chCount, state.isPlaying) {
            if (state.isPlaying) {
              false
            } else {
              (0 until chCount).all { ch -> visualizer.getOrElse(96 + ch) { 0f } <= 0.004f }
            }
          }

          Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            SwissKicker("CHANNEL METERS · $layoutName", color = InkDim)
            if (metersIdle) {
              Text(
                text = "STANDBY",
                style = MaterialTheme.typography.labelSmall,
                color = InkMute,
              )
            }
          }

          Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (ch in 0 until chCount) {
              val lbl = chLabels.getOrElse(ch) { "CH${ch + 1}" }
              ChannelMeterBar(
                label = lbl,
                peak = visualizer.getOrElse(96 + ch) { 0f },
                rms = visualizer.getOrElse(104 + ch) { 0f },
                hold = visualizer.getOrElse(112 + ch) { 0f },
              )
            }
          }
        }

        else -> {
          Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            SwissKicker("AUDIO SIGNAL CHAIN", color = InkDim)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
              SwissGhostButton("DSP", onClick = onJumpToDsp)
              SwissGhostButton("MIX/EQ", onClick = onJumpToEq)
            }
          }

          if (state.signalPath.stages.isEmpty()) {
            Text(
              text = "Start playback to inspect the active 64-bit audio signal chain.",
              style = MaterialTheme.typography.bodyMedium,
              color = InkMute,
            )
          } else {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
              state.signalPath.stages.forEach { stage ->
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
                  Box(
                    modifier = Modifier
                      .padding(top = 5.dp, end = 10.dp)
                      .size(8.dp)
                      .clip(RoundedCornerShape(2.dp))
                      .background(if (stage.lossless) Mint else Brass),
                  )
                  Column(modifier = Modifier.weight(1f)) {
                    Text(
                      text = stage.title.uppercase(),
                      style = MaterialTheme.typography.labelSmall,
                      fontWeight = FontWeight.Bold,
                      color = Ink,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                      text = stage.detail,
                      style = MaterialTheme.typography.bodySmall.copy(fontFamily = TechnicalMono),
                      color = InkDim,
                    )
                  }
                }
              }
            }
          }
        }
      }
    }
  }
}

@Composable
private fun PatchbayRow(label: String, value: String, valueColor: Color) {
  Row(
    modifier = Modifier
      .fillMaxWidth()
      .padding(horizontal = 8.dp, vertical = 4.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Text(
      text = label,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.Bold,
      color = InkMute,
      modifier = Modifier.width(34.dp),
    )
    Text(
      text = value,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.Medium,
      color = valueColor,
      maxLines = 2,
      overflow = TextOverflow.Ellipsis,
      modifier = Modifier.weight(1f),
    )
  }
}
