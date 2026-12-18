package com.sonora.hiresplayer.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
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

  Column(
    modifier = Modifier
      .fillMaxSize()
      .verticalScroll(scroll)
      .padding(horizontal = 16.dp, vertical = 14.dp),
    verticalArrangement = Arrangement.spacedBy(16.dp),
  ) {
    if (info == null) {
      SwissModuleCard(index = "00", title = "SONORA HI-RES MASTERING CONSOLE") {
        Text(
          text = "Open local audio files or restore the studio reference catalog.",
          fontFamily = EditorialSerif,
          fontSize = 22.sp,
          lineHeight = 28.sp,
          color = Ink,
        )
        Spacer(Modifier.height(8.dp))
        Text(
          text = "SYMPHONIA NATIVE PCM · NATIVE DSD64–512 (DSF/DFF) · 64-BIT SINC UPSAMPLER · AUDIOGATE AUTO VOLUME",
          fontFamily = TechnicalMono,
          fontSize = 10.sp,
          color = Mint,
        )
        Spacer(Modifier.height(16.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
          SwissPrimaryButton("+ ADD MUSIC FILES", onClick = onOpenFiles)
          SwissSecondaryButton("RESTORE STUDIO REFERENCES", onClick = onRestoreReferences, accent = Brass)
        }
      }
      return
    }

    // ── Hero Album Art + Track Metadata Card ──
    Column(
      modifier = Modifier
        .fillMaxWidth()
        .clip(RoundedCornerShape(6.dp))
        .background(Surface)
        .border(1.dp, Rule, RoundedCornerShape(6.dp))
        .padding(16.dp),
    ) {
      // Top Album Artwork Plate centered
      Box(
        modifier = Modifier
          .fillMaxWidth()
          .wrapContentWidth(Alignment.CenterHorizontally)
          .size(216.dp)
          .clip(RoundedCornerShape(5.dp))
          .background(Well)
          .border(1.dp, RuleStrong, RoundedCornerShape(5.dp)),
        contentAlignment = Alignment.Center,
      ) {
        if (coverBitmap != null) {
          Image(
            bitmap = coverBitmap,
            contentDescription = info.title,
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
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
              fontFamily = TechnicalMono,
              fontSize = 11.sp,
              color = InkMute,
            )
          }
        }
      }

      Spacer(Modifier.height(14.dp))

      // Certification Stamps
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        if (info.isDsd) {
          SwissStampTag(info.codec, Brass, Brass)
        } else if (info.isHires) {
          SwissStampTag("HI-RES MASTER", Brass, Brass)
        }
        if (state.upsampled) {
          SwissStampTag("↑ ${formatRate(state.outputSampleRate)}", Signal, Signal)
        }
        if (info.channels > 2) {
          SwissStampTag(info.channelLayout, Ink, RuleStrong)
        }
        if (state.downmixed) {
          SwissStampTag("${state.sourceChannels}→${state.outputChannels}CH MATRIX", InkDim, Rule)
        }
        if (state.signalPath.bitPerfect) {
          SwissStampTag("● BIT-PERFECT", Mint, Mint)
        }
        if (info.isDemo) {
          SwissStampTag("STUDIO REF", Brass, RuleStrong)
        }
      }

      Spacer(Modifier.height(12.dp))

      // Editorial Serif Track Title / Artist / Album
      Text(
        text = info.title,
        fontFamily = EditorialSerif,
        fontSize = 24.sp,
        lineHeight = 30.sp,
        color = Ink,
      )
      if (info.artist.isNotBlank()) {
        Spacer(Modifier.height(3.dp))
        Text(
          text = info.artist,
          fontFamily = EditorialSerif,
          fontSize = 16.sp,
          color = InkDim,
        )
      }
      if (info.album.isNotBlank()) {
        Spacer(Modifier.height(4.dp))
        Text(
          text = info.album.uppercase(),
          fontFamily = TechnicalMono,
          fontSize = 10.sp,
          color = InkMute,
        )
      }

      Spacer(Modifier.height(14.dp))

      // ── Atelier R1 3-Row Studio Patchbay Telemetry Strip (IN → DSP → OUT) ──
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

      SwissSubGroup(fillColor = Well, borderColor = Rule) {
        PatchbayRow("IN", inSummary, Ink)
        Spacer(Modifier.height(5.dp))
        PatchbayRow("DSP", dspSummary, if (dspParts.isNotEmpty() || state.signalPath.bitPerfect) Mint else InkMute)
        Spacer(Modifier.height(5.dp))
        PatchbayRow("OUT", outSummary, Ink)
      }

      Spacer(Modifier.height(14.dp))

      // Precision Scrub Rail
      SwissScrubBar(
        position = state.position,
        duration = state.duration,
        onSeek = onSeek,
      )
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
      ) {
        Text(formatTime(state.position), fontFamily = TechnicalMono, fontSize = 10.5.sp, color = Ink)
        Text(formatTime(state.duration), fontFamily = TechnicalMono, fontSize = 10.5.sp, color = InkMute)
      }

      Spacer(Modifier.height(12.dp))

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
        )
        AtelierTransportChip("⏮", onClick = onPrev)
        AtelierPlayDialButton(
          isPlaying = state.isPlaying,
          onClick = onTogglePlayPause,
        )
        AtelierTransportChip("⏭", onClick = onNext)
        val (repLbl, repAccent) = when (state.config.repeatMode) {
          "One" -> "RPT" to Brass
          "Once" -> "RPT 1" to Mint
          else -> "RPT" to null
        }
        AtelierTransportChip(label = repLbl, onClick = onCycleRepeat, activeAccent = repAccent)
      }

      Spacer(Modifier.height(12.dp))
      SwissHairline()
      Spacer(Modifier.height(10.dp))

      // Volume + 1-Tap AudioGate Auto Adjust Volume Row
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        SwissGhostButton(
          label = if (state.muted || state.config.volume <= 0.001f) "MUTE" else "VOL",
          onClick = onToggleMute,
          accent = if (state.muted) Alert else null,
        )
        Spacer(Modifier.width(8.dp))
        SwissSlider(
          value = state.config.volume,
          onValueChange = onSetVolume,
          valueRange = 0f..1f,
          modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        val volText = if (state.muted || state.config.volume <= 0.001f) {
          "-∞ dB"
        } else {
          String.format("%+.1f dB", 20f * log10(state.config.volume))
        }
        Text(volText, fontFamily = TechnicalMono, fontSize = 10.sp, color = InkDim)
      }

      Spacer(Modifier.height(8.dp))

      // Quick DSP & AudioGate Auto Volume Row
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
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
              av.analyzing -> "AUTO · ${avMode.uppercase()} (SCAN)"
              av.active -> String.format("AUTO · %s (%+.1f dB)", avMode.uppercase(), av.appliedGainDb)
              else -> "AUTO · ${avMode.uppercase()}"
            }
          }
        }
        SwissSecondaryButton(avText, onClick = onCycleAutoVolume, accent = avAccent)

        val upLbl = when (state.config.upsampleMode) {
          "Bypass" -> "UPSAMPLER · BYPASS"
          "Fixed" -> "UPSAMPLER · ${formatRate(state.config.upsampleFixedRate)}"
          else -> "UPSAMPLER · ${state.config.upsampleMode.removePrefix("Factor").uppercase()}"
        }
        SwissSecondaryButton(
          label = upLbl,
          onClick = onJumpToDsp,
          accent = if (state.config.upsampleMode != "Bypass") Signal else null,
        )

        if (state.config.upmixMode != "Off") {
          val upmixShort = when (state.config.upmixMode) {
            "Quad40" -> "4.0"
            "Surround51" -> "5.1"
            "Surround71" -> "7.1"
            else -> state.config.upmixMode
          }
          SwissSecondaryButton(
            label = "UPMIX · $upmixShort",
            onClick = onJumpToEq,
            accent = Mint,
          )
        }

        SwissSecondaryButton(
          label = if (state.config.eqEnabled) "EQ · ${state.config.eqPresetName.uppercase()}" else "EQ · FLAT",
          onClick = onJumpToEq,
          accent = if (state.config.eqEnabled) Brass else null,
        )

        SwissGhostButton("⏹ STOP", onClick = onStop)
      }
    }

    // ── 01 / Atelier R1 Ink Curve Spectrum Analyzer ──
    SwissModuleCard(index = "01", title = "SPECTRUM ANALYZER · INK CURVE FFT") {
      SpectrumAnalyzerCanvas(visualizer = visualizer)
    }

    // ── 02 / Multi-Channel Peak / RMS Meter Bridge (expands live for 4.0 / 5.1 / 7.1 upmix) ──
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
    SwissModuleCard(index = "02", title = "CHANNEL METER BRIDGE · $layoutName") {
      Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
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

    // ── 03 / Audio Signal Chain ──
    if (state.signalPath.stages.isNotEmpty()) {
      SwissModuleCard(index = "03", title = "AUDIO SIGNAL CHAIN") {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
          state.signalPath.stages.forEach { stage ->
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
              Text(
                text = "■",
                fontSize = 8.sp,
                color = if (stage.lossless) Mint else Brass,
                modifier = Modifier.padding(top = 3.dp, end = 8.dp),
              )
              Column(modifier = Modifier.weight(1f)) {
                Text(
                  text = stage.title.uppercase(),
                  fontFamily = TechnicalMono,
                  fontSize = 10.sp,
                  fontWeight = FontWeight.Bold,
                  color = Ink,
                )
                Text(
                  text = stage.detail,
                  fontFamily = TechnicalMono,
                  fontSize = 10.5.sp,
                  color = InkDim,
                )
              }
            }
          }
        }
      }
    }

    state.errorMessage?.let { err ->
      SwissSubGroup(borderColor = Alert, fillColor = Surface) {
        Text(err, fontFamily = TechnicalMono, fontSize = 11.sp, color = Alert)
      }
    }
  }
}

@Composable
private fun PatchbayRow(label: String, value: String, valueColor: androidx.compose.ui.graphics.Color) {
  Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
    Text(
      text = label,
      fontFamily = TechnicalMono,
      fontSize = 9.5.sp,
      fontWeight = FontWeight.Bold,
      color = InkMute,
      modifier = Modifier.width(34.dp),
    )
    Text(
      text = value,
      fontFamily = TechnicalMono,
      fontSize = 10.5.sp,
      fontWeight = FontWeight.Medium,
      color = valueColor,
      maxLines = 2,
      overflow = TextOverflow.Ellipsis,
      modifier = Modifier.weight(1f),
    )
  }
}
