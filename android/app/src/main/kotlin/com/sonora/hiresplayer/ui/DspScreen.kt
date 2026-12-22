package com.sonora.hiresplayer.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.sonora.hiresplayer.ConfigUi
import com.sonora.hiresplayer.SonoraState
import com.sonora.hiresplayer.ui.theme.*
import kotlin.math.abs

private enum class DspHelpTopic {
  Upsampling,
  Dsd,
  AutoVolume,
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DspScreen(
  state: SonoraState,
  onUpdateConfig: ((ConfigUi) -> ConfigUi) -> Unit,
  onReanalyzeAutoVolume: () -> Unit,
  pluginsContent: (@Composable () -> Unit)? = null,
  activePluginCount: Int = 0,
) {
  var selectedSubTab by rememberSaveable { mutableIntStateOf(0) }

  if (pluginsContent != null) {
    Column(modifier = Modifier.fillMaxSize()) {
      SwissSegmentedBar(
        options = listOf(
          "DSP ENGINE",
          if (activePluginCount > 0) "PLUGINS ($activePluginCount)" else "PLUGINS",
        ),
        selectedIndex = selectedSubTab,
        onSelect = { selectedSubTab = it },
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
      )
      Box(
        modifier = Modifier
          .weight(1f)
          .fillMaxWidth(),
      ) {
        if (selectedSubTab == 1) {
          pluginsContent()
        } else {
          DspEngineContent(
            state = state,
            onUpdateConfig = onUpdateConfig,
            onReanalyzeAutoVolume = onReanalyzeAutoVolume,
          )
        }
      }
    }
  } else {
    DspEngineContent(
      state = state,
      onUpdateConfig = onUpdateConfig,
      onReanalyzeAutoVolume = onReanalyzeAutoVolume,
    )
  }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DspEngineContent(
  state: SonoraState,
  onUpdateConfig: ((ConfigUi) -> ConfigUi) -> Unit,
  onReanalyzeAutoVolume: () -> Unit,
) {
  val scroll = rememberScrollState()
  val cfg = state.config
  var advOpen by rememberSaveable { mutableStateOf(false) }
  var helpTopic by remember { mutableStateOf<DspHelpTopic?>(null) }

  Column(
    modifier = Modifier
      .fillMaxSize()
      .verticalScroll(scroll)
      .padding(horizontal = 16.dp, vertical = 12.dp),
    verticalArrangement = Arrangement.spacedBy(16.dp),
  ) {
    // ── 01 / Quick Audio Profiles & 64-Bit Upsampler ──
    SwissModuleCard(
      index = "01",
      title = "QUICK AUDIO PROFILES & UPSAMPLING",
      headerAction = {
        AtelierIconButton(
          icon = SonoraIconHelp,
          contentDescription = "Help for Audio Profiles and Upsampling",
          onClick = { helpTopic = DspHelpTopic.Upsampling },
          tint = InkDim,
          borderColor = null,
          iconSize = 18,
        )
      },
    ) {
      Text(
        text = "Pick a one-tap profile to start, or customize integer oversampling up to 192 kHz on Android AudioTrack.",
        style = MaterialTheme.typography.bodyMedium,
        color = InkDim,
      )
      Spacer(Modifier.height(12.dp))

      val isBitPerfect = cfg.upsampleMode == "Bypass" && cfg.autoVolMode == "Off"
      val isHiResSmooth = cfg.upsampleMode == "Factor2x" && cfg.autoVolMode == "Song"
      val isStudioMax =
        cfg.upsampleMode == "Fixed" && cfg.upsampleFixedRate == 192_000 && cfg.resamplerQuality == "Reference"

      BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
        val fontScale = LocalDensity.current.fontScale
        val stackVertically = maxWidth < 480.dp || fontScale >= 1.15f

        val onSelectBitPerfect = {
          onUpdateConfig {
            it.copy(
              upsampleMode = "Bypass",
              headroomDb = 0.0f,
              autoVolMode = "Off",
            )
          }
        }
        val onSelectHiResSmooth = {
          onUpdateConfig {
            it.copy(
              upsampleMode = "Factor2x",
              resamplerQuality = "Audiophile",
              filterRolloff = "Sharp",
              headroomDb = -1.0f,
              dsdOutputMode = "Pcm176k",
              autoVolMode = "Song",
            )
          }
        }
        val onSelectStudioMax = {
          onUpdateConfig {
            it.copy(
              upsampleMode = "Fixed",
              upsampleFixedRate = 192_000,
              resamplerQuality = "Reference",
              filterRolloff = "Sharp",
              headroomDb = -1.0f,
              dsdOutputMode = "Pcm352k",
              autoVolMode = "Song",
            )
          }
        }

        if (stackVertically) {
          Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ProfileCard(
              title = "Bit-Perfect",
              tag = "PURIST",
              subtitle = "Original file, zero DSP",
              selected = isBitPerfect,
              accent = Mint,
              modifier = Modifier.fillMaxWidth(),
              onClick = onSelectBitPerfect,
            )
            ProfileCard(
              title = "Hi-Res Smooth",
              tag = "RECOMMENDED",
              subtitle = "2× smooth upsampling + song auto-level",
              selected = isHiResSmooth,
              accent = Signal,
              modifier = Modifier.fillMaxWidth(),
              onClick = onSelectHiResSmooth,
            )
            ProfileCard(
              title = "Studio Max",
              tag = "192 KHZ",
              subtitle = "192 kHz reference filter + song auto-level",
              selected = isStudioMax,
              accent = Brass,
              modifier = Modifier.fillMaxWidth(),
              onClick = onSelectStudioMax,
            )
          }
        } else {
          Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
          ) {
            ProfileCard(
              title = "Bit-Perfect",
              tag = "PURIST",
              subtitle = "Original file, zero DSP",
              selected = isBitPerfect,
              accent = Mint,
              modifier = Modifier.weight(1f),
              onClick = onSelectBitPerfect,
            )
            ProfileCard(
              title = "Hi-Res Smooth",
              tag = "RECOMMENDED",
              subtitle = "2× smooth upsampling + song auto-level",
              selected = isHiResSmooth,
              accent = Signal,
              modifier = Modifier.weight(1f),
              onClick = onSelectHiResSmooth,
            )
            ProfileCard(
              title = "Studio Max",
              tag = "192 KHZ",
              subtitle = "192 kHz reference filter + song auto-level",
              selected = isStudioMax,
              accent = Brass,
              modifier = Modifier.weight(1f),
              onClick = onSelectStudioMax,
            )
          }
        }
      }

      Spacer(Modifier.height(14.dp))

      SwissKicker("UPSAMPLING MODE")
      Spacer(Modifier.height(6.dp))
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        listOf(
          "Bypass" to "Off (Original)",
          "Factor2x" to "Smart 2×",
          "Factor4x" to "4× Integer",
          "Factor8x" to "8× Integer",
          "Fixed" to "Fixed Rate",
        ).forEach { (id, lbl) ->
          SwissToggleChip(
            label = lbl,
            selected = cfg.upsampleMode == id,
            accent = if (id == "Fixed") Brass else Signal,
            onClick = { onUpdateConfig { it.copy(upsampleMode = id) } },
          )
        }
      }
      Spacer(Modifier.height(6.dp))
      val upsampleHint = when (cfg.upsampleMode) {
        "Bypass" -> "Passes audio at its original sample rate with zero resampling."
        "Factor2x" -> "Doubles 44.1→88.2 kHz or 48→96 kHz to ease DAC reconstruction filtering."
        "Factor4x" -> "Quadruples sample rate for ultra-gentle high-frequency imaging."
        "Factor8x" -> "Maximum integer oversampling, clamped safely to device limits."
        else -> "Locks every track to one consistent output sample rate."
      }
      Text(
        text = upsampleHint,
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkMute,
      )

      if (cfg.upsampleMode == "Fixed") {
        Spacer(Modifier.height(12.dp))
        SwissKicker("TARGET RATE")
        Spacer(Modifier.height(6.dp))
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          listOf(
            44_100 to "44.1 kHz",
            48_000 to "48 kHz",
            88_200 to "88.2 kHz",
            96_000 to "96 kHz",
            176_400 to "176.4 kHz",
            192_000 to "192 kHz",
          ).forEach { (rate, lbl) ->
            SwissToggleChip(
              label = lbl,
              selected = cfg.upsampleFixedRate == rate,
              accent = Brass,
              onClick = { onUpdateConfig { it.copy(upsampleFixedRate = rate) } },
            )
          }
        }
      }

      Spacer(Modifier.height(14.dp))
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(min = 48.dp)
          .clip(RoundedCornerShape(8.dp))
          .background(Ground)
          .border(1.dp, Rule, RoundedCornerShape(8.dp))
          .clickable { advOpen = !advOpen }
          .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Icon(
          imageVector = if (advOpen) SonoraIconArrowDown else SonoraIconChevronRight,
          contentDescription = null,
          tint = InkDim,
          modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(8.dp))
        Text(
          text = "ADVANCED FILTER & HEADROOM",
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          color = InkDim,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        Text(
          text = "${cfg.resamplerQuality.uppercase()} · ${cfg.filterRolloff.uppercase()}",
          style = MaterialTheme.typography.labelSmall,
          color = InkMute,
          maxLines = 1,
        )
      }

      if (advOpen) {
        Spacer(Modifier.height(12.dp))
        SwissKicker("FILTER QUALITY")
        Spacer(Modifier.height(6.dp))
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          listOf(
            "Fast" to "Fast (64-tap)",
            "High" to "High (128-tap)",
            "Audiophile" to "Audiophile (256-tap)",
            "Reference" to "Reference (512-tap)",
          ).forEach { (id, lbl) ->
            SwissToggleChip(
              label = lbl,
              selected = cfg.resamplerQuality == id,
              accent = Signal,
              onClick = { onUpdateConfig { it.copy(resamplerQuality = id) } },
            )
          }
        }
        Spacer(Modifier.height(6.dp))
        Text(
          text = "Higher tap counts steepen anti-aliasing precision at slightly higher battery usage.",
          style = MaterialTheme.typography.labelSmall,
          fontFamily = CleanSans,
          fontWeight = FontWeight.Normal,
          color = InkMute,
        )

        Spacer(Modifier.height(12.dp))
        SwissKicker("FILTER ROLL-OFF")
        Spacer(Modifier.height(6.dp))
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          listOf(
            "Sharp" to "Sharp (0.95)",
            "Balanced" to "Balanced (0.91)",
            "Gentle" to "Gentle (0.85)",
          ).forEach { (id, lbl) ->
            SwissToggleChip(
              label = lbl,
              selected = cfg.filterRolloff == id,
              accent = Brass,
              onClick = { onUpdateConfig { it.copy(filterRolloff = id) } },
            )
          }
        }
        Spacer(Modifier.height(6.dp))
        val rolloffHint = when (cfg.filterRolloff) {
          "Sharp" -> "Preserves maximum treble extension right up to Nyquist."
          "Balanced" -> "Balances crisp top-end detail with lower pre-ringing."
          else -> "Softer high-frequency roll-off for relaxed listening on bright gear."
        }
        Text(
          text = rolloffHint,
          style = MaterialTheme.typography.labelSmall,
          fontFamily = CleanSans,
          fontWeight = FontWeight.Normal,
          color = InkMute,
        )

        Spacer(Modifier.height(12.dp))
        Row(
          modifier = Modifier.fillMaxWidth(),
          horizontalArrangement = Arrangement.SpaceBetween,
          verticalAlignment = Alignment.CenterVertically,
        ) {
          SwissKicker("DIGITAL HEADROOM")
          Box(
            contentAlignment = Alignment.CenterEnd,
            modifier = Modifier.widthIn(min = 68.dp),
          ) {
            Text(
              text = "-6.0 dB",
              style = MaterialTheme.typography.labelMedium,
              maxLines = 1,
              softWrap = false,
              modifier = Modifier
                .alpha(0f)
                .clearAndSetSemantics {},
            )
            Text(
              text = String.format("%.1f dB", cfg.headroomDb),
              style = MaterialTheme.typography.labelMedium,
              color = Ink,
              textAlign = TextAlign.End,
              maxLines = 1,
              softWrap = false,
            )
          }
        }
        SwissSlider(
          value = cfg.headroomDb,
          onValueChange = { v -> onUpdateConfig { it.copy(headroomDb = v) } },
          valueRange = -6.0f..0.0f,
          contentDescription = "Digital headroom",
        )
        Text(
          text = "Recommended -1.0 dB prevents inter-sample clipping when upsampling loud masters.",
          style = MaterialTheme.typography.labelSmall,
          fontFamily = CleanSans,
          fontWeight = FontWeight.Normal,
          color = InkMute,
        )
        Spacer(Modifier.height(6.dp))
        Row(
          modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(6.dp))
            .clickable { onUpdateConfig { it.copy(softClip = !it.softClip) } }
            .semantics(mergeDescendants = true) {
              role = Role.Checkbox
              stateDescription = if (cfg.softClip) "Checked" else "Unchecked"
            }
            .padding(horizontal = 4.dp),
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Checkbox(
            checked = cfg.softClip,
            onCheckedChange = null,
            colors = CheckboxDefaults.colors(checkedColor = Signal),
          )
          Spacer(Modifier.width(12.dp))
          Text(
            "Soft-Clip Peak Limiter",
            style = MaterialTheme.typography.bodyMedium,
            color = InkDim,
          )
        }
      }
    }

    // ── 02 / Native DSD Engine ──
    SwissModuleCard(
      index = "02",
      title = "NATIVE DSD ENGINE · DSF / DFF · DSD64–512",
      headerAction = {
        AtelierIconButton(
          icon = SonoraIconHelp,
          contentDescription = "Help for Native DSD Engine",
          onClick = { helpTopic = DspHelpTopic.Dsd },
          tint = InkDim,
          borderColor = null,
          iconSize = 18,
        )
      },
    ) {
      Text(
        text = "Plays 1-bit DSD studio files cleanly on Android by converting them to high-resolution PCM with ultrasonic noise filtering.",
        style = MaterialTheme.typography.bodyMedium,
        color = InkDim,
      )
      Spacer(Modifier.height(12.dp))

      SwissKicker("PCM DECIMATION RATE")
      Spacer(Modifier.height(6.dp))
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        listOf(
          "Pcm88k" to "88.2 kHz",
          "Pcm176k" to "176.4 kHz (Audiophile)",
          "Pcm352k" to "352.8 kHz (DXD)",
        ).forEach { (id, lbl) ->
          SwissToggleChip(
            label = lbl,
            selected = cfg.dsdOutputMode == id,
            accent = Brass,
            onClick = { onUpdateConfig { it.copy(dsdOutputMode = id) } },
          )
        }
      }
      Spacer(Modifier.height(6.dp))
      Text(
        text = "176.4 kHz gives the best detail-to-battery ratio; 352.8 kHz DXD preserves full studio bandwidth.",
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkMute,
      )

      Spacer(Modifier.height(12.dp))
      SwissKicker("ULTRASONIC LOW-PASS FILTER")
      Spacer(Modifier.height(6.dp))
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        listOf(24_000, 30_000, 40_000, 50_000).forEach { hz ->
          SwissToggleChip(
            label = "${hz / 1000} kHz",
            selected = cfg.dsdCutoffHz == hz,
            accent = Signal,
            onClick = { onUpdateConfig { it.copy(dsdCutoffHz = hz) } },
          )
        }
      }
      Spacer(Modifier.height(6.dp))
      Text(
        text = "Filters ultrasonic DSD modulation noise above the audible band (30 kHz recommended for most headphones).",
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkMute,
      )

      Spacer(Modifier.height(8.dp))
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(min = 48.dp)
          .clip(RoundedCornerShape(6.dp))
          .clickable { onUpdateConfig { it.copy(dsdGainBoost6db = !it.dsdGainBoost6db) } }
          .semantics(mergeDescendants = true) {
            role = Role.Checkbox
            stateDescription = if (cfg.dsdGainBoost6db) "Checked" else "Unchecked"
          }
          .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Checkbox(
          checked = cfg.dsdGainBoost6db,
          onCheckedChange = null,
          colors = CheckboxDefaults.colors(checkedColor = Brass),
        )
        Spacer(Modifier.width(12.dp))
        Text(
          "+6 dB SACD Gain Compensation",
          style = MaterialTheme.typography.bodyMedium,
          color = InkDim,
        )
      }
      Text(
        text = "Brings quiet SACD transfers up to match standard PCM playback volume.",
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkMute,
      )
    }

    // ── 03 / Auto-Level Playback Volume ──
    SwissModuleCard(
      index = "03",
      title = "AUTO-LEVEL PLAYBACK VOLUME",
      headerAction = {
        AtelierIconButton(
          icon = SonoraIconHelp,
          contentDescription = "Help for Auto-Level Playback Volume",
          onClick = { helpTopic = DspHelpTopic.AutoVolume },
          tint = InkDim,
          borderColor = null,
          iconSize = 18,
        )
      },
    ) {
      Text(
        text = "Automatically matches playback volume across quiet and loud PCM or DSD tracks without altering your audio files.",
        style = MaterialTheme.typography.bodyMedium,
        color = InkDim,
      )
      Spacer(Modifier.height(12.dp))

      SwissKicker("AUTO-LEVEL MODE")
      Spacer(Modifier.height(6.dp))
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        listOf(
          Triple("Off", "Off", Ink),
          Triple("Song", "Match Songs", Mint),
          Triple("Album", "Keep Album Feel", Brass),
        ).forEach { (id, lbl, accent) ->
          SwissToggleChip(
            label = lbl,
            selected = cfg.autoVolMode == id,
            accent = accent,
            onClick = { onUpdateConfig { it.copy(autoVolMode = id) } },
          )
        }
      }
      Spacer(Modifier.height(6.dp))
      val autoVolHint = when (cfg.autoVolMode) {
        "Song" -> "Automatically evens out quiet and loud songs across mixed playlists."
        "Album" -> "Levels albums while preserving soft-to-loud contrasts between tracks."
        else -> "Plays every track at its raw mastered loudness."
      }
      Text(
        text = autoVolHint,
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkMute,
      )

      Spacer(Modifier.height(12.dp))
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
      ) {
        SwissKicker("TARGET LOUDNESS")
        Box(
          contentAlignment = Alignment.CenterEnd,
          modifier = Modifier.widthIn(min = 82.dp),
        ) {
          Text(
            text = "-24.0 LUFS",
            style = MaterialTheme.typography.labelMedium,
            maxLines = 1,
            softWrap = false,
            modifier = Modifier
              .alpha(0f)
              .clearAndSetSemantics {},
          )
          Text(
            text = String.format("%.1f LUFS", cfg.autoVolTargetLufs),
            style = MaterialTheme.typography.labelMedium,
            color = Signal,
            textAlign = TextAlign.End,
            maxLines = 1,
            softWrap = false,
          )
        }
      }
      Spacer(Modifier.height(6.dp))
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        listOf(
          -23.0f to "-23 EBU R128",
          -18.0f to "-18 ReplayGain",
          -16.0f to "-16 Audiophile",
          -14.0f to "-14 Streaming",
        ).forEach { (lufs, lbl) ->
          SwissToggleChip(
            label = lbl,
            selected = abs(cfg.autoVolTargetLufs - lufs) < 0.15f,
            accent = Signal,
            onClick = { onUpdateConfig { it.copy(autoVolTargetLufs = lufs) } },
          )
        }
      }
      SwissSlider(
        value = cfg.autoVolTargetLufs,
        onValueChange = { v -> onUpdateConfig { it.copy(autoVolTargetLufs = v) } },
        valueRange = -24.0f..-10.0f,
        contentDescription = "Target loudness in LUFS",
      )
      Text(
        text = "Lower LUFS (-23 to -18) preserves wider headroom; -16 to -14 plays louder on portable headphones.",
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkMute,
      )

      Spacer(Modifier.height(6.dp))
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(min = 48.dp)
          .clip(RoundedCornerShape(6.dp))
          .clickable { onUpdateConfig { it.copy(autoVolPreventClipping = !it.autoVolPreventClipping) } }
          .semantics(mergeDescendants = true) {
            role = Role.Checkbox
            stateDescription = if (cfg.autoVolPreventClipping) "Checked" else "Unchecked"
          }
          .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Checkbox(
          checked = cfg.autoVolPreventClipping,
          onCheckedChange = null,
          colors = CheckboxDefaults.colors(checkedColor = Mint),
        )
        Spacer(Modifier.width(12.dp))
        Text(
          "Prevent Clipping (-1.0 dBFS Peak Ceiling)",
          style = MaterialTheme.typography.bodyMedium,
          color = InkDim,
        )
      }
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(min = 48.dp)
          .clip(RoundedCornerShape(6.dp))
          .clickable { onUpdateConfig { it.copy(autoVolPreferRgTags = !it.autoVolPreferRgTags) } }
          .semantics(mergeDescendants = true) {
            role = Role.Checkbox
            stateDescription = if (cfg.autoVolPreferRgTags) "Checked" else "Unchecked"
          }
          .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Checkbox(
          checked = cfg.autoVolPreferRgTags,
          onCheckedChange = null,
          colors = CheckboxDefaults.colors(checkedColor = Brass),
        )
        Spacer(Modifier.width(12.dp))
        Text(
          "Prefer Embedded ReplayGain / R128 Tags",
          style = MaterialTheme.typography.bodyMedium,
          color = InkDim,
        )
      }

      Spacer(Modifier.height(10.dp))

      // Live Loudness Telemetry Readout
      val av = state.autoVolume
      Column(
        modifier = Modifier
          .fillMaxWidth()
          .clip(RoundedCornerShape(10.dp))
          .background(Ground)
          .border(1.dp, Rule, RoundedCornerShape(10.dp))
          .padding(12.dp),
      ) {
        Row(
          modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp),
          verticalAlignment = Alignment.CenterVertically,
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          SwissKicker("LIVE LOUDNESS TELEMETRY", color = Brass, modifier = Modifier.weight(1f))
          if (cfg.autoVolMode != "Off" && state.trackInfo != null) {
            SwissGhostButton(label = "RE-ANALYZE", onClick = onReanalyzeAutoVolume)
          }
        }
        Spacer(Modifier.height(8.dp))

        val (statusTxt, statusCol) = when {
          cfg.autoVolMode == "Off" -> "OFF · ORIGINAL MASTER LEVEL" to InkMute
          av.analyzing -> "ANALYZING ${cfg.autoVolMode.uppercase()} LOUDNESS…" to Signal
          av.active -> "ACTIVE · ${cfg.autoVolMode.uppercase()} MODE" to Mint
          else -> "READY · LOAD A TRACK" to InkMute
        }
        val measTxt = when {
          av.measuredLufs != null && av.peakDbfs != null ->
            String.format("%.1f LUFS · PEAK %.1f dBFS", av.measuredLufs, av.peakDbfs)
          av.measuredLufs != null -> String.format("%.1f LUFS", av.measuredLufs)
          else -> "—"
        }
        val (gainTxt, gainCol) = when {
          cfg.autoVolMode == "Off" || !av.active -> "0.0 dB" to InkMute
          av.peakLimited -> String.format("%+.1f dB (PEAK SAFE)", av.appliedGainDb) to Signal
          av.appliedGainDb > 0.05f -> String.format("%+.1f dB", av.appliedGainDb) to Brass
          else -> String.format("%+.1f dB", av.appliedGainDb) to Mint
        }

        TelemetryRow("STATUS", statusTxt, statusCol, bold = true)
        TelemetryRow("MEASURED", measTxt, Ink)
        TelemetryRow("APPLIED GAIN", gainTxt, gainCol, bold = true)
        TelemetryRow("SOURCE", av.sourceLabel, InkDim)
      }
    }
  }

  helpTopic?.let { topic ->
    when (topic) {
      DspHelpTopic.Upsampling -> SwissHelpBottomSheet(
        title = "Audio Profiles & Upsampling",
        items = listOf(
          "Bit-Perfect vs. Upsampling" to
            "Bit-Perfect sends the decoded sample stream straight through without resampling or volume leveling. Smart 2× and higher integer modes shift digital imaging farther above 20 kHz using a 64-bit sinc filter so your DAC works more gently.",
          "Filter Quality & Roll-Off" to
            "Tap count (64 to 512) sets how steep and accurate the sinc filter is. Sharp preserves full treble extension; Balanced reduces transient pre-ringing; Gentle yields a softer top end on bright headphones.",
          "Digital Headroom & Soft-Clip" to
            "High-level masters can exceed 0 dBFS between samples once resampled. Keeping -1.0 dB headroom and Soft-Clip enabled prevents harsh digital clipping.",
        ),
        onDismiss = { helpTopic = null },
      )
      DspHelpTopic.Dsd -> SwissHelpBottomSheet(
        title = "Native DSD Engine",
        items = listOf(
          "PCM Decimation Rate" to
            "Android AudioTrack outputs PCM. Sonora uses a linear-phase Blackman-Harris FIR polyphase decimator to convert 1-bit DSD64–DSD512 directly into 88.2 kHz, 176.4 kHz (Audiophile), or 352.8 kHz (DXD) 32-bit float PCM.",
          "Ultrasonic Low-Pass Cutoffs" to
            "DSD shapes quantization noise into ultrasonic frequencies above 20 kHz. A 30 kHz cutoff removes high-frequency noise cleanly while preserving full audible air; 24 kHz filters more aggressively and 50 kHz leaves widest bandwidth.",
          "+6 dB SACD Gain Compensation" to
            "SACD masters are encoded roughly 6 dB quieter than standard CDs and FLAC files. Enabling +6 dB compensation matches DSD loudness to your PCM library.",
        ),
        onDismiss = { helpTopic = null },
      )
      DspHelpTopic.AutoVolume -> SwissHelpBottomSheet(
        title = "EBU R128 / LUFS Auto-Level",
        items = listOf(
          "What Is LUFS?" to
            "Loudness Units relative to Full Scale (ITU-R BS.1770-4 / EBU R128) measures how loud a track actually sounds to human ears rather than just peak level.",
          "Match Songs vs. Keep Album Feel" to
            "Match Songs adjusts each track individually so mixed playlists stay at an even volume. Keep Album Feel applies one consistent gain per album so quiet interludes stay softer than loud finales.",
          "Peak Ceiling & ReplayGain Tags" to
            "Prevent Clipping caps gain so peaks stay below -1.0 dBFS. When embedded ReplayGain or R128 tags exist, Sonora applies them instantly without waiting for a scan.",
        ),
        onDismiss = { helpTopic = null },
      )
    }
  }
}

@Composable
private fun TelemetryRow(
  label: String,
  value: String,
  color: Color,
  bold: Boolean = false,
) {
  Row(
    modifier = Modifier
      .fillMaxWidth()
      .padding(vertical = 3.dp),
    verticalAlignment = Alignment.Top,
  ) {
    Text(
      text = label,
      style = MaterialTheme.typography.labelSmall,
      color = InkMute,
      modifier = Modifier.widthIn(min = 104.dp),
    )
    Spacer(Modifier.width(8.dp))
    Text(
      text = value,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal,
      color = color,
      modifier = Modifier.weight(1f),
    )
  }
}

@Composable
private fun ProfileCard(
  title: String,
  tag: String,
  subtitle: String,
  selected: Boolean,
  accent: Color,
  modifier: Modifier = Modifier,
  onClick: () -> Unit,
) {
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    interactionSource = interactionSource,
    shape = RoundedCornerShape(8.dp),
    color = if (selected) SurfaceAlt else Ground,
    border = BorderStroke(if (selected) 1.5.dp else 1.dp, if (selected) accent else Rule),
    modifier = modifier
      .heightIn(min = 68.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .semantics(mergeDescendants = true) {
        this.selected = selected
        role = Role.Button
      },
  ) {
    Column(
      modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        Text(
          text = title,
          style = MaterialTheme.typography.titleMedium,
          fontWeight = FontWeight.Bold,
          color = if (selected) accent else Ink,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.weight(1f),
        )
        SwissStampTag(
          text = tag,
          textColor = if (selected) accent else InkMute,
          borderColor = if (selected) accent else RuleStrong,
        )
      }
      Spacer(Modifier.height(4.dp))
      Text(
        text = subtitle,
        style = MaterialTheme.typography.labelSmall,
        fontFamily = CleanSans,
        fontWeight = FontWeight.Normal,
        color = InkDim,
        maxLines = 3,
        overflow = TextOverflow.Ellipsis,
      )
    }
  }
}
