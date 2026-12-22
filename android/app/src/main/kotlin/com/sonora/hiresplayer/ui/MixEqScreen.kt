package com.sonora.hiresplayer.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.sonora.hiresplayer.ConfigUi
import com.sonora.hiresplayer.SonoraState
import com.sonora.hiresplayer.ui.theme.*
import kotlin.math.*

private val EQ_FREQUENCIES = doubleArrayOf(
  31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
)
private val EQ_SHORT_LABELS = listOf("31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k")
private val EQ_BAND_NAMES = listOf("31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz")

private val EQ_PRESETS: List<Triple<String, Float, List<Float>>> = listOf(
  Triple("Flat", 0.0f, List(10) { 0.0f }),
  Triple("Audiophile Warm", -1.0f, listOf(1.5f, 2.0f, 1.5f, 0.5f, 0.0f, -0.5f, 0.0f, 1.0f, 1.5f, 1.0f)),
  Triple("Studio Reference", 0.0f, listOf(0.5f, 0.0f, 0.0f, -0.5f, 0.0f, 0.0f, 0.5f, 0.5f, 1.0f, 0.5f)),
  Triple("Vocal Clarity", -1.5f, listOf(-1.0f, -0.5f, 0.0f, 1.5f, 3.0f, 3.5f, 2.5f, 1.0f, 0.5f, 0.0f)),
  Triple("Deep Bass", -3.0f, listOf(5.0f, 4.5f, 3.0f, 1.0f, 0.0f, 0.0f, 0.5f, 1.0f, 1.0f, 0.5f)),
  Triple("Classical Hall", -1.0f, listOf(1.0f, 0.5f, 0.0f, 0.0f, -0.5f, -0.5f, 0.5f, 1.5f, 2.5f, 2.0f)),
  Triple("Jazz Club", -1.0f, listOf(2.0f, 1.5f, 1.0f, 1.5f, -0.5f, -0.5f, 0.5f, 1.5f, 2.0f, 1.5f)),
  Triple("Electronic", -2.5f, listOf(4.0f, 3.5f, 1.5f, 0.0f, -1.0f, 0.5f, 1.5f, 2.5f, 3.5f, 3.0f)),
)

private data class EqCurveSlot(
  val preampDb: Float,
  val bandsDb: List<Float>,
  val presetName: String,
)

private val EqCurveSlotSaver: Saver<EqCurveSlot, Any> = listSaver(
  save = { slot ->
    buildList<Any>(12) {
      add(slot.preampDb)
      add(slot.presetName)
      for (i in 0 until 10) {
        add(slot.bandsDb.getOrElse(i) { 0f })
      }
    }
  },
  restore = { saved ->
    val preamp = (saved.getOrNull(0) as? Float) ?: 0f
    val preset = (saved.getOrNull(1) as? String) ?: "Flat"
    val bands = List(10) { i -> (saved.getOrNull(2 + i) as? Float) ?: 0f }
    EqCurveSlot(preampDb = preamp, bandsDb = bands, presetName = preset)
  },
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MixEqScreen(
  state: SonoraState,
  visualizer: FloatArray,
  onUpdateConfig: ((ConfigUi) -> ConfigUi) -> Unit,
  onToggleMuteChannel: (Int) -> Unit,
  onToggleSoloChannel: (Int) -> Unit,
  onResetMuteSolo: () -> Unit,
) {
  val scroll = rememberScrollState()
  val cfg = state.config
  var activeDeck by rememberSaveable { mutableIntStateOf(0) }
  var showMixerHelp by remember { mutableStateOf(false) }
  var showEqHelp by remember { mutableStateOf(false) }

  // Local A / B Compare state persisted across tab switches and rotation
  var activeAbSlot by rememberSaveable { mutableStateOf("A") }
  var slotA by rememberSaveable(stateSaver = EqCurveSlotSaver) {
    mutableStateOf(
      EqCurveSlot(
        preampDb = cfg.eqPreampDb,
        bandsDb = List(10) { i -> cfg.eqBandsDb.getOrElse(i) { 0f } },
        presetName = cfg.eqPresetName,
      ),
    )
  }
  var slotB by rememberSaveable(stateSaver = EqCurveSlotSaver) {
    mutableStateOf(
      EqCurveSlot(
        preampDb = 0.0f,
        bandsDb = List(10) { 0.0f },
        presetName = "Flat",
      ),
    )
  }

  Column(
    modifier = Modifier
      .fillMaxSize()
      .verticalScroll(scroll)
      .padding(horizontal = 16.dp, vertical = 12.dp),
    verticalArrangement = Arrangement.spacedBy(14.dp),
  ) {
    SwissSegmentedBar(
      options = listOf("MIXER & UPMIX", "10-BAND EQ"),
      selectedIndex = activeDeck,
      onSelect = { activeDeck = it },
    )

    if (activeDeck == 0) {
      // ═══════════════════════════════════════════════════════════════════════
      // SUB-DECK 1: MIXER & UPMIX (Channel Console directly paired with Upmixer)
      // ═══════════════════════════════════════════════════════════════════════

      // ── 01 / Live Channel Console (Directly paired with Upmixer below) ──
      val chCount = state.activeChannels.coerceIn(1, 8)
      val chLabels = state.activeChannelLabels
      val chLayout = when (chCount) {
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

      SwissModuleCard(
        index = "01",
        title = "CHANNEL CONSOLE · $chLayout",
        headerAction = {
          Row(
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            SwissGhostButton("RESET M/S", onClick = onResetMuteSolo)
            AtelierIconButton(
              icon = SonoraIconHelp,
              contentDescription = "Mixer and upmixer help",
              onClick = { showMixerHelp = true },
              tint = InkDim,
              borderColor = null,
            )
          }
        },
      ) {
        if (metersIdle) {
          Text(
            text = "Standby · Press Play to monitor live channel levels and test Mute (M) or Solo (S).",
            style = MaterialTheme.typography.bodySmall,
            color = InkMute,
          )
          Spacer(Modifier.height(8.dp))
        }
        for (ch in 0 until chCount) {
          val lbl = chLabels.getOrElse(ch) { "CH${ch + 1}" }
          MiniChannelClickableRow(
            label = lbl,
            peak = visualizer.getOrElse(96 + ch) { 0f },
            rms = visualizer.getOrElse(104 + ch) { 0f },
            hold = visualizer.getOrElse(112 + ch) { 0f },
            muted = state.channelMuted.getOrElse(ch) { false },
            solo = state.channelSolo.getOrElse(ch) { false },
            onToggleMute = { onToggleMuteChannel(ch) },
            onToggleSolo = { onToggleSoloChannel(ch) },
          )
        }
      }

      // ── 02 / Multi-Channel Upmixer (4.0 / 5.1 / 7.1) ──
      SwissModuleCard(
        index = "02",
        title = "SURROUND UPMIXER · 4.0 / 5.1 / 7.1",
        headerAction = {
          AtelierIconButton(
            icon = SonoraIconHelp,
            contentDescription = "Upmixer parameter guide",
            onClick = { showMixerHelp = true },
            tint = InkDim,
            borderColor = null,
          )
        },
      ) {
        Text(
          text = "Expands stereo tracks into a virtual surround stage using 64-bit spatial processing, folded cleanly for headphones or speakers.",
          style = MaterialTheme.typography.bodyMedium,
          color = InkDim,
        )
        Spacer(Modifier.height(12.dp))

        SwissKicker("UPMIX TARGET")
        Spacer(Modifier.height(8.dp))
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          listOf(
            "Off" to "OFF (SOURCE)",
            "Quad40" to "4.0 QUAD",
            "Surround51" to "5.1 SURROUND",
            "Surround71" to "7.1 SURROUND",
          ).forEach { (id, lbl) ->
            SwissToggleChip(
              label = lbl,
              selected = cfg.upmixMode == id,
              accent = Signal,
              onClick = { onUpdateConfig { it.copy(upmixMode = id) } },
            )
          }
        }

        if (cfg.upmixMode != "Off") {
          Spacer(Modifier.height(12.dp))

          SwissKicker("UPMIX STYLE")
          Spacer(Modifier.height(8.dp))
          FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
          ) {
            listOf(
              "StudioSurround" to "STUDIO SURROUND",
              "ConcertHall" to "CONCERT HALL",
              "MultiStereo" to "MULTI-STEREO",
            ).forEach { (id, lbl) ->
              SwissToggleChip(
                label = lbl,
                selected = cfg.upmixAlgorithm == id,
                accent = Mint,
                onClick = { onUpdateConfig { it.copy(upmixAlgorithm = id) } },
              )
            }
          }

          Spacer(Modifier.height(12.dp))
          LabeledValueSliderRow(
            label = "CENTER WIDTH",
            valueText = String.format("%.2f", cfg.upmixCenterWidth),
            value = cfg.upmixCenterWidth,
            range = 0f..1f,
            accent = Mint,
            hint = "Focuses vocals dead-center (0.00) or spreads them across front speakers (1.00).",
          ) { v -> onUpdateConfig { it.copy(upmixCenterWidth = v) } }

          Spacer(Modifier.height(6.dp))
          LabeledSliderRow(
            label = "SURROUND LEVEL",
            value = cfg.upmixSurroundLevelDb,
            range = -12f..3f,
            suffix = " dB",
            accent = Mint,
            hint = "Balances rear ambient channels against the main front stage.",
          ) { v -> onUpdateConfig { it.copy(upmixSurroundLevelDb = v) } }

          Spacer(Modifier.height(6.dp))
          LabeledValueSliderRow(
            label = "LFE CROSSOVER",
            valueText = String.format("%.0f Hz", cfg.upmixLfeCrossoverHz),
            value = cfg.upmixLfeCrossoverHz,
            range = 40f..160f,
            accent = Brass,
            hint = "Routes deep bass below this frequency to the subwoofer channel (.1).",
          ) { v -> onUpdateConfig { it.copy(upmixLfeCrossoverHz = v) } }

          Spacer(Modifier.height(6.dp))
          LabeledValueSliderRow(
            label = "SURROUND HAAS DELAY",
            valueText = String.format("%.1f ms", cfg.upmixSurroundDelayMs),
            value = cfg.upmixSurroundDelayMs,
            range = 0f..25f,
            accent = Signal,
            hint = "Adds subtle rear delay so the listening space feels wider and more natural.",
          ) { v -> onUpdateConfig { it.copy(upmixSurroundDelayMs = v) } }
        }
      }

      // ── 03 / Downmix & Output Matrix ──
      SwissModuleCard(
        index = "03",
        title = "DOWNMIX & HEADPHONE MATRIX",
      ) {
        SwissKicker("ROUTING MODE")
        Spacer(Modifier.height(8.dp))
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          listOf(
            "Auto" to "AUTO",
            "NativePassthrough" to "NATIVE",
            "StereoItu" to "STEREO (ITU)",
            "HeadphoneSpatial" to "HEADPHONE SPATIAL",
          ).forEach { (id, lbl) ->
            SwissToggleChip(
              label = lbl,
              selected = cfg.downmixMode == id,
              accent = Signal,
              onClick = { onUpdateConfig { it.copy(downmixMode = id) } },
            )
          }
        }

        Spacer(Modifier.height(10.dp))
        LabeledSliderRow(
          label = "CENTER GAIN",
          value = cfg.centerGainDb,
          range = -12f..6f,
          suffix = " dB",
          hint = "Adjusts vocal and dialogue presence when folding surround tracks to stereo.",
        ) { v -> onUpdateConfig { it.copy(centerGainDb = v) } }

        Spacer(Modifier.height(6.dp))
        LabeledSliderRow(
          label = "SURROUND GAIN",
          value = cfg.surroundGainDb,
          range = -12f..6f,
          suffix = " dB",
        ) { v -> onUpdateConfig { it.copy(surroundGainDb = v) } }

        Row(
          verticalAlignment = Alignment.CenterVertically,
          modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(6.dp))
            .clickable { onUpdateConfig { it.copy(includeLfe = !it.includeLfe) } }
            .semantics(mergeDescendants = true) {
              role = Role.Checkbox
              stateDescription = if (cfg.includeLfe) "Checked" else "Unchecked"
            },
        ) {
          Checkbox(
            checked = cfg.includeLfe,
            onCheckedChange = null,
            colors = CheckboxDefaults.colors(checkedColor = Brass, uncheckedColor = InkMute),
          )
          Spacer(Modifier.width(4.dp))
          Text(
            text = "Include LFE (.1 Subwoofer) in Downmix",
            style = MaterialTheme.typography.bodyMedium,
            color = InkDim,
          )
        }

        if (cfg.includeLfe) {
          LabeledSliderRow("LFE GAIN", cfg.lfeGainDb, -15f..3f, " dB") { v ->
            onUpdateConfig { it.copy(lfeGainDb = v) }
          }
        }

        if (cfg.downmixMode == "HeadphoneSpatial") {
          Spacer(Modifier.height(4.dp))
          LabeledValueSliderRow(
            label = "SPATIAL CROSSFEED",
            valueText = String.format("%.0f%%", cfg.crossfeedAmount * 100f),
            value = cfg.crossfeedAmount * 100f,
            range = 0f..50f,
            accent = Signal,
            hint = "Blends a small amount of left/right signal to reduce headphone fatigue.",
          ) { v -> onUpdateConfig { it.copy(crossfeedAmount = v / 100f) } }
        }
      }
    } else {
      // ═══════════════════════════════════════════════════════════════════════
      // SUB-DECK 2: PEACE 10-BAND 64-BIT EQUALIZER
      // ═══════════════════════════════════════════════════════════════════════
      val applySlot: (String, EqCurveSlot) -> Unit = { targetSlot, curve ->
        activeAbSlot = targetSlot
        onUpdateConfig {
          it.copy(
            eqEnabled = true,
            eqPreampDb = curve.preampDb,
            eqBandsDb = curve.bandsDb,
            eqPresetName = curve.presetName,
          )
        }
      }

      SwissModuleCard(
        index = "01",
        title = "PEACE 10-BAND 64-BIT EQUALIZER",
        headerAction = {
          AtelierIconButton(
            icon = SonoraIconHelp,
            contentDescription = "Equalizer help",
            onClick = { showEqHelp = true },
            tint = InkDim,
            borderColor = null,
          )
        },
      ) {
        // Primary EQ Switches + A / B Compare Bar
        FlowRow(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          SwissToggleChip(
            label = if (cfg.eqEnabled) "ACTIVE" else "BYPASS",
            selected = cfg.eqEnabled,
            accent = Brass,
            onClick = { onUpdateConfig { it.copy(eqEnabled = !it.eqEnabled) } },
            modifier = Modifier.widthIn(min = 84.dp),
          )
          SwissToggleChip(
            label = if (cfg.eqPreventClipping) "NO-CLIP ON" else "NO-CLIP OFF",
            selected = cfg.eqPreventClipping,
            accent = Mint,
            onClick = { onUpdateConfig { it.copy(eqPreventClipping = !it.eqPreventClipping) } },
            modifier = Modifier.widthIn(min = 114.dp),
          )
          SwissToggleChip(
            label = "A",
            selected = activeAbSlot == "A",
            accent = Signal,
            onClick = { if (activeAbSlot != "A") applySlot("A", slotA) },
          )
          SwissToggleChip(
            label = "B",
            selected = activeAbSlot == "B",
            accent = Signal,
            onClick = { if (activeAbSlot != "B") applySlot("B", slotB) },
          )
          SwissGhostButton(
            label = "A→B",
            onClick = {
              slotB = slotA.copy(bandsDb = slotA.bandsDb.toList())
              if (activeAbSlot == "B") {
                applySlot("B", slotB)
              }
            },
            accent = InkDim,
            modifier = Modifier.semantics {
              contentDescription = "Copy equalizer curve A to slot B"
            },
          )
        }

        Spacer(Modifier.height(12.dp))

        // Live Analytical Biquad EQ Frequency Response Curve (20 Hz – 20 kHz)
        EqResponseCurveCanvas(
          bandsDb = cfg.eqBandsDb,
          preampDb = cfg.eqPreampDb,
          enabled = cfg.eqEnabled,
          preventClipping = cfg.eqPreventClipping,
        )

        Spacer(Modifier.height(12.dp))

        // Clean Horizontally Scrollable Preset Strip
        Row(
          modifier = Modifier.fillMaxWidth(),
          horizontalArrangement = Arrangement.SpaceBetween,
          verticalAlignment = Alignment.CenterVertically,
        ) {
          SwissKicker("PRESETS")
          Text(
            text = "SLOT $activeAbSlot · ${cfg.eqPresetName.uppercase()}",
            style = MaterialTheme.typography.labelSmall,
            color = Brass,
          )
        }
        Spacer(Modifier.height(8.dp))
        Row(
          modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState()),
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          EQ_PRESETS.forEach { (name, preamp, bands) ->
            SwissToggleChip(
              label = name.uppercase(),
              selected = cfg.eqPresetName == name,
              accent = Brass,
              onClick = {
                val updated = EqCurveSlot(preamp, bands, name)
                if (activeAbSlot == "A") slotA = updated else slotB = updated
                onUpdateConfig {
                  it.copy(
                    eqEnabled = name != "Flat",
                    eqPreampDb = preamp,
                    eqBandsDb = bands,
                    eqPresetName = name,
                  )
                }
              },
            )
          }
        }

        Spacer(Modifier.height(12.dp))

        // Preamp Row with Tap-to-Reset Value Pill
        SwissSubGroup(fillColor = Ground) {
          Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            SwissKicker("PREAMP GAIN")
            TapResetValuePill(
              text = String.format("%+.1f dB", cfg.eqPreampDb),
              isDefault = abs(cfg.eqPreampDb) < 0.05f,
              accent = Brass,
              contentDescription = "Preamp gain ${String.format("%+.1f dB", cfg.eqPreampDb)}. Tap to reset to 0 dB",
              onReset = {
                val updated = EqCurveSlot(0f, List(10) { i -> cfg.eqBandsDb.getOrElse(i) { 0f } }, "Custom")
                if (activeAbSlot == "A") slotA = updated else slotB = updated
                onUpdateConfig { it.copy(eqPreampDb = 0f, eqPresetName = "Custom") }
              },
            )
          }
          SwissSlider(
            value = cfg.eqPreampDb,
            onValueChange = { v ->
              val updated = EqCurveSlot(v, List(10) { i -> cfg.eqBandsDb.getOrElse(i) { 0f } }, "Custom")
              if (activeAbSlot == "A") slotA = updated else slotB = updated
              onUpdateConfig { it.copy(eqPreampDb = v, eqPresetName = "Custom") }
            },
            valueRange = -12f..12f,
            accent = Brass,
            contentDescription = "Preamp gain",
          )

          Spacer(Modifier.height(6.dp))
          SwissHairline()
          Spacer(Modifier.height(10.dp))

          // Touch-Friendly Horizontal-Scrollable Vertical Fader Bank (10 Bands)
          Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            SwissKicker("10-BAND VERTICAL FADERS")
            Text(
              text = "TAP dB TO ZERO",
              style = MaterialTheme.typography.labelSmall,
              color = InkMute,
            )
          }
          Spacer(Modifier.height(8.dp))

          Row(
            modifier = Modifier
              .fillMaxWidth()
              .horizontalScroll(rememberScrollState())
              .padding(vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
          ) {
            for (i in 0 until 10) {
              val valDb = cfg.eqBandsDb.getOrElse(i) { 0f }
              VerticalEqBandFader(
                shortLabel = EQ_SHORT_LABELS[i],
                bandName = EQ_BAND_NAMES[i],
                valueDb = valDb,
                eqEnabled = cfg.eqEnabled,
                onValueChange = { newVal ->
                  val updatedBands = cfg.eqBandsDb.toMutableList().apply {
                    while (size < 10) add(0f)
                    this[i] = newVal
                  }
                  val updated = EqCurveSlot(cfg.eqPreampDb, updatedBands, "Custom")
                  if (activeAbSlot == "A") slotA = updated else slotB = updated
                  onUpdateConfig {
                    it.copy(
                      eqEnabled = true,
                      eqBandsDb = updatedBands,
                      eqPresetName = "Custom",
                    )
                  }
                },
                onResetZero = {
                  val updatedBands = cfg.eqBandsDb.toMutableList().apply {
                    while (size < 10) add(0f)
                    this[i] = 0f
                  }
                  val updated = EqCurveSlot(cfg.eqPreampDb, updatedBands, "Custom")
                  if (activeAbSlot == "A") slotA = updated else slotB = updated
                  onUpdateConfig {
                    it.copy(
                      eqEnabled = true,
                      eqBandsDb = updatedBands,
                      eqPresetName = "Custom",
                    )
                  }
                },
              )
            }
          }

          Spacer(Modifier.height(10.dp))
          SwissHairline()
          Spacer(Modifier.height(10.dp))

          // Peace Stereo Effects: Tap-to-Center L/R Balance, Swap L/R, Mono Sum
          val balText = when {
            cfg.eqBalance < -0.02f -> String.format("L %.0f%%", -cfg.eqBalance * 100f)
            cfg.eqBalance > 0.02f -> String.format("R %.0f%%", cfg.eqBalance * 100f)
            else -> "CENTER"
          }
          Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            SwissKicker("L / R BALANCE")
            TapResetValuePill(
              text = balText,
              isDefault = abs(cfg.eqBalance) <= 0.02f,
              accent = Brass,
              contentDescription = "Stereo balance $balText. Tap to center",
              onReset = { onUpdateConfig { it.copy(eqEnabled = true, eqBalance = 0f) } },
            )
          }
          SwissSlider(
            value = cfg.eqBalance,
            onValueChange = { v -> onUpdateConfig { it.copy(eqEnabled = true, eqBalance = v) } },
            valueRange = -1f..1f,
            accent = Brass,
            contentDescription = "Left right stereo balance",
          )

          Spacer(Modifier.height(6.dp))
          FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
          ) {
            SwissToggleChip(
              label = "SWAP L/R",
              selected = cfg.eqSwapLr,
              accent = Signal,
              onClick = { onUpdateConfig { it.copy(eqEnabled = true, eqSwapLr = !it.eqSwapLr) } },
            )
            SwissToggleChip(
              label = "MONO SUM",
              selected = cfg.eqMono,
              accent = Brass,
              onClick = { onUpdateConfig { it.copy(eqEnabled = true, eqMono = !it.eqMono) } },
            )
          }
        }
      }
    }
  }

  if (showMixerHelp) {
    SwissHelpBottomSheet(
      title = "Mixer & Upmixer Guide",
      items = listOf(
        "Channel Console (M / S)" to "Monitor real-time peak and RMS levels per channel. Tap M to mute a channel or S to solo it while auditioning surround upmixing or downmix balance.",
        "Surround Upmixer (4.0 / 5.1 / 7.1)" to "Creates virtual surround channels from stereo recordings using 64-bit constant-power Mid/Side extraction and ambient delay lines, then folds cleanly for headphones or speakers.",
        "Center Width" to "Controls how tightly center-panned vocals anchor to the Center channel (0.00 = locked center, 1.00 = wider blend into Front Left & Right).",
        "LFE Crossover" to "24 dB/oct Linkwitz-Riley split that redirects deep sub-bass below the chosen Hz threshold to the .1 subwoofer channel.",
        "Surround Haas Delay" to "Applies a short psychoacoustic delay (0–25 ms) to surround channels so ambient cues feel spacious without muddying the front image.",
        "Headphone Spatial Crossfeed" to "Feeds a subtle filtered portion of each channel into the opposite ear to replicate natural speaker acoustics on headphones.",
      ),
      onDismiss = { showMixerHelp = false },
    )
  }

  if (showEqHelp) {
    SwissHelpBottomSheet(
      title = "10-Band Parametric EQ Guide",
      items = listOf(
        "64-Bit Biquad Curve" to "Displays the true combined frequency response from 20 Hz to 20 kHz (31 Hz low shelf, 8 peaking bands, and 16 kHz high shelf) including preamp and No-Clip trim.",
        "Preamp & No-Clip Guard" to "Boosting EQ bands can push peaks above 0 dBFS and cause harsh digital clipping. Keep No-Clip ON to automatically pull headroom down to a safe ceiling, or adjust Preamp manually.",
        "A / B Compare" to "Hold two EQ curves side-by-side in slots A and B to audition tweaks instantly. Tap A→B to copy your Slot A curve into Slot B as a starting point.",
        "Quick Zero & Center" to "Tap any fader's dB readout to snap that band back to 0.0 dB. Tap the Preamp or L / R Balance readout pill to reset it to zero/center.",
        "Stereo Effects" to "Balance shifts left/right level, Swap L/R reverses stereo channels (handy for reversed cables), and Mono Sum combines both channels to check phase coherence.",
      ),
      onDismiss = { showEqHelp = false },
    )
  }
}

@Composable
private fun EqResponseCurveCanvas(
  bandsDb: List<Float>,
  preampDb: Float,
  enabled: Boolean,
  preventClipping: Boolean,
) {
  val colors = LocalSonoraColors.current
  val curveSampleCount = 96

  val (dbs, maxBoost, effPre) = remember(bandsDb, preampDb, preventClipping) {
    val logMin = ln(20.0)
    val logMax = ln(20_000.0)
    val fs = 48_000.0
    val out = FloatArray(curveSampleCount)
    var maxB = 0f
    for (i in 0 until curveSampleCount) {
      val f = exp(logMin + (logMax - logMin) * (i.toDouble() / (curveSampleCount - 1).toDouble()))
      var mag2 = 1.0
      for (idx in 0 until 10) {
        val g = bandsDb.getOrElse(idx) { 0f }.toDouble()
        val ft = when (idx) {
          0 -> EqFilterKind.LowShelf
          9 -> EqFilterKind.HighShelf
          else -> EqFilterKind.Peak
        }
        mag2 *= evalBiquadMagSq(ft, fs, EQ_FREQUENCIES[idx], 1.414, g, f)
      }
      val db = (10.0 * log10(mag2.coerceAtLeast(1e-12))).toFloat()
      out[i] = db
      if (db > maxB) maxB = db
    }
    val effectivePreamp = if (preventClipping && preampDb + maxB > 0f) {
      -maxB - 0.1f
    } else {
      preampDb
    }
    Triple(out, maxB, effectivePreamp)
  }

  val finalPeak = effPre + maxBoost
  val (statusText, statusColor) = when {
    !enabled -> "BYPASSED" to InkMute
    finalPeak > 0.05f -> String.format("CLIP RISK %+.1f dB", finalPeak) to Alert
    preventClipping && maxBoost > 0.1f -> String.format("NO-CLIP AUTO %+.1f dB", effPre) to Mint
    else -> String.format("SAFE · PEAK %+.1f dB", finalPeak) to Mint
  }

  Column(
    modifier = Modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(8.dp))
      .background(Well)
      .border(1.dp, Rule, RoundedCornerShape(8.dp))
      .padding(horizontal = 12.dp, vertical = 10.dp)
      .semantics(mergeDescendants = true) {
        contentDescription = "Equalizer frequency response curve, $statusText"
      },
  ) {
    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.SpaceBetween,
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(
        text = "BIQUAD RESPONSE",
        style = MaterialTheme.typography.labelSmall,
        color = InkMute,
      )
      Text(
        text = statusText,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.Bold,
        color = statusColor,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
      )
    }

    Spacer(Modifier.height(6.dp))

    Canvas(
      modifier = Modifier
        .fillMaxWidth()
        .height(112.dp),
    ) {
      val padTop = 8.dp.toPx()
      val padBot = 8.dp.toPx()
      val plotH = (size.height - padTop - padBot).coerceAtLeast(12f)
      val midY = padTop + plotH * 0.5f
      val scaleY = (plotH * 0.45f) / 18f

      // +12 / 0 / -12 dB reference hairlines
      for (db in floatArrayOf(-12f, 0f, 12f)) {
        val y = midY - db * scaleY
        drawLine(
          color = if (db == 0f) colors.ruleStrong else colors.rule.copy(alpha = 0.6f),
          start = Offset(0f, y),
          end = Offset(size.width, y),
          strokeWidth = if (db == 0f) 1.2.dp.toPx() else 1.dp.toPx(),
        )
      }

      val linePath = Path()
      val fillPath = Path()
      val pts = Array(curveSampleCount) { i ->
        val x = size.width * (i.toFloat() / (curveSampleCount - 1).toFloat())
        val y = (midY - (dbs[i] + effPre) * scaleY).coerceIn(padTop, padTop + plotH)
        Offset(x, y)
      }

      linePath.moveTo(pts[0].x, pts[0].y)
      fillPath.moveTo(pts[0].x, midY)
      fillPath.lineTo(pts[0].x, pts[0].y)
      for (i in 1 until curveSampleCount) {
        linePath.lineTo(pts[i].x, pts[i].y)
        fillPath.lineTo(pts[i].x, pts[i].y)
      }
      fillPath.lineTo(pts.last().x, midY)
      fillPath.close()

      val curveAccent = if (enabled) colors.signal else colors.inkMute
      drawPath(
        path = fillPath,
        color = curveAccent.copy(alpha = if (colors.isDark) 0.22f else 0.16f),
      )
      drawPath(
        path = linePath,
        color = if (enabled) colors.ink else colors.inkMute,
        style = Stroke(width = 2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
      )

      // 10 Band control nodes along log frequency axis
      val logMin = ln(20.0)
      val logMax = ln(20_000.0)
      val dotRadius = 3.dp.toPx()
      for (i in 0 until 10) {
        val g = bandsDb.getOrElse(i) { 0f }
        val frac = ((ln(EQ_FREQUENCIES[i]) - logMin) / (logMax - logMin)).toFloat().coerceIn(0f, 1f)
        val x = size.width * frac
        val y = (midY - (g + effPre) * scaleY).coerceIn(padTop, padTop + plotH)
        drawCircle(
          color = curveAccent,
          radius = dotRadius,
          center = Offset(x, y),
        )
      }
    }

    Spacer(Modifier.height(4.dp))
    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.SpaceBetween,
    ) {
      listOf("20Hz", "125Hz", "500Hz", "2kHz", "8kHz", "20kHz").forEach { lbl ->
        Text(
          text = lbl,
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Medium,
          color = InkMute,
          maxLines = 1,
          softWrap = false,
        )
      }
    }
  }
}

@Composable
private fun VerticalEqBandFader(
  shortLabel: String,
  bandName: String,
  valueDb: Float,
  eqEnabled: Boolean,
  onValueChange: (Float) -> Unit,
  onResetZero: () -> Unit,
) {
  val colors = LocalSonoraColors.current
  val currentOnValueChange by rememberUpdatedState(onValueChange)
  var localDragDb by remember { mutableStateOf<Float?>(null) }
  val shownDb = (localDragDb ?: valueDb).coerceIn(-12f, 12f)
  val isNonZero = abs(shownDb) >= 0.1f

  Column(
    horizontalAlignment = Alignment.CenterHorizontally,
    modifier = Modifier
      .width(56.dp)
      .clip(RoundedCornerShape(8.dp))
      .background(Well)
      .border(1.dp, if (isNonZero && eqEnabled) RuleStrong else Rule, RoundedCornerShape(8.dp))
      .padding(vertical = 4.dp),
  ) {
    // Tappable dB Value Readout -> Resets band to 0.0 dB (48 dp touch height)
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier
        .fillMaxWidth()
        .heightIn(min = 48.dp)
        .clickable(onClick = onResetZero)
        .semantics(mergeDescendants = true) {
          contentDescription = "$bandName gain ${String.format("%+.1f dB", shownDb)}. Tap to reset to 0 dB"
          role = Role.Button
        },
    ) {
      Text(
        text = if (abs(shownDb) < 0.05f) "0.0" else String.format("%+.1f", shownDb),
        style = MaterialTheme.typography.labelSmall,
        fontWeight = if (isNonZero) FontWeight.Bold else FontWeight.Medium,
        color = when {
          !eqEnabled -> InkMute
          isNonZero -> Signal
          else -> InkDim
        },
        maxLines = 1,
        softWrap = false,
      )
    }

    // Tactile Vertical Fader Rail (consumes vertical drag cleanly so parent scroll doesn't steal it)
    Box(
      modifier = Modifier
        .width(52.dp)
        .height(164.dp)
        .semantics {
          contentDescription = "$bandName equalizer fader"
          stateDescription = String.format("%+.1f dB", shownDb)
          progressBarRangeInfo = ProgressBarRangeInfo(shownDb, -12f..12f)
          setProgress { target ->
            val clamped = (target.coerceIn(-12f, 12f) * 2f).roundToInt() / 2f
            onValueChange(clamped)
            true
          }
        }
        .pointerInput(Unit) {
          detectTapGestures { offset ->
            val padPx = 14.dp.toPx()
            val trackH = (size.height - padPx * 2f).coerceAtLeast(1f)
            val norm = 1f - ((offset.y - padPx) / trackH).coerceIn(0f, 1f)
            val db = ((norm * 24f - 12f) * 2f).roundToInt() / 2f
            currentOnValueChange(db)
          }
        }
        .pointerInput(Unit) {
          detectVerticalDragGestures(
            onDragStart = { offset ->
              val padPx = 14.dp.toPx()
              val trackH = (size.height - padPx * 2f).coerceAtLeast(1f)
              val norm = 1f - ((offset.y - padPx) / trackH).coerceIn(0f, 1f)
              val db = ((norm * 24f - 12f) * 2f).roundToInt() / 2f
              localDragDb = db
              currentOnValueChange(db)
            },
            onVerticalDrag = { change, _ ->
              change.consume()
              val padPx = 14.dp.toPx()
              val trackH = (size.height - padPx * 2f).coerceAtLeast(1f)
              val norm = 1f - ((change.position.y - padPx) / trackH).coerceIn(0f, 1f)
              val db = ((norm * 24f - 12f) * 2f).roundToInt() / 2f
              localDragDb = db
              currentOnValueChange(db)
            },
            onDragEnd = { localDragDb = null },
            onDragCancel = { localDragDb = null },
          )
        },
    ) {
      Canvas(modifier = Modifier.fillMaxSize()) {
        val cx = size.width * 0.5f
        val padY = 14.dp.toPx()
        val topY = padY
        val botY = size.height - padY
        val midY = (topY + botY) * 0.5f
        val trackH = (botY - topY).coerceAtLeast(1f)

        // Subtle scale ticks (+12, +6, 0, -6, -12)
        for (step in -2..2) {
          val ty = midY - (step / 2f) * (trackH * 0.5f)
          val tickHalf = if (step == 0) 12.dp.toPx() else 7.dp.toPx()
          drawLine(
            color = if (step == 0) colors.ruleStrong else colors.rule,
            start = Offset(cx - tickHalf, ty),
            end = Offset(cx + tickHalf, ty),
            strokeWidth = if (step == 0) 1.5.dp.toPx() else 1.dp.toPx(),
          )
        }

        // Recessed vertical track slot
        drawLine(
          color = colors.rule,
          start = Offset(cx, topY),
          end = Offset(cx, botY),
          strokeWidth = 4.dp.toPx(),
          cap = StrokeCap.Round,
        )

        // Active fill from 0 dB center to knob position
        val norm = ((shownDb + 12f) / 24f).coerceIn(0f, 1f)
        val knobY = botY - norm * trackH
        val activeColor = if (eqEnabled) colors.signal else colors.inkMute
        if (abs(knobY - midY) > 1f) {
          drawLine(
            color = activeColor,
            start = Offset(cx, midY),
            end = Offset(cx, knobY),
            strokeWidth = 4.dp.toPx(),
            cap = StrokeCap.Round,
          )
        }

        // Hardware fader cap
        val capW = 28.dp.toPx()
        val capH = 14.dp.toPx()
        val capTopLeft = Offset(cx - capW * 0.5f, knobY - capH * 0.5f)
        drawRoundRect(
          color = colors.surfaceAlt,
          topLeft = capTopLeft,
          size = Size(capW, capH),
          cornerRadius = CornerRadius(3.dp.toPx()),
        )
        drawRoundRect(
          color = if (isNonZero && eqEnabled) activeColor else colors.ruleStrong,
          topLeft = capTopLeft,
          size = Size(capW, capH),
          cornerRadius = CornerRadius(3.dp.toPx()),
          style = Stroke(width = 1.4.dp.toPx()),
        )
        drawLine(
          color = colors.ink,
          start = Offset(cx - capW * 0.28f, knobY),
          end = Offset(cx + capW * 0.28f, knobY),
          strokeWidth = 1.6.dp.toPx(),
          cap = StrokeCap.Round,
        )
      }
    }

    Spacer(Modifier.height(4.dp))
    Text(
      text = shortLabel,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.Bold,
      color = InkDim,
      maxLines = 1,
      softWrap = false,
      modifier = Modifier.padding(bottom = 4.dp),
    )
  }
}

@Composable
private fun TapResetValuePill(
  text: String,
  isDefault: Boolean,
  accent: Color,
  contentDescription: String,
  onReset: () -> Unit,
) {
  Surface(
    onClick = onReset,
    shape = RoundedCornerShape(6.dp),
    color = if (isDefault) Color.Transparent else SurfaceAlt,
    border = BorderStroke(1.dp, if (isDefault) Rule else accent),
    modifier = Modifier
      .widthIn(min = 76.dp)
      .heightIn(min = 48.dp)
      .semantics {
        this.contentDescription = contentDescription
        role = Role.Button
      },
  ) {
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
      Text(
        text = text,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.Bold,
        textAlign = TextAlign.Center,
        color = if (isDefault) InkDim else accent,
        maxLines = 1,
        softWrap = false,
      )
    }
  }
}

@Composable
private fun LabeledValueSliderRow(
  label: String,
  valueText: String,
  value: Float,
  range: ClosedFloatingPointRange<Float>,
  accent: Color = Signal,
  hint: String? = null,
  onChange: (Float) -> Unit,
) {
  Column(modifier = Modifier.fillMaxWidth()) {
    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.SpaceBetween,
      verticalAlignment = Alignment.CenterVertically,
    ) {
      SwissKicker(label)
      Text(
        text = valueText,
        style = MaterialTheme.typography.labelSmall,
        textAlign = TextAlign.End,
        color = Ink,
        maxLines = 1,
        softWrap = false,
        modifier = Modifier.widthIn(min = 60.dp),
      )
    }
    if (hint != null) {
      Spacer(Modifier.height(2.dp))
      Text(hint, style = MaterialTheme.typography.bodySmall, color = InkMute)
    }
    SwissSlider(
      value = value,
      onValueChange = onChange,
      valueRange = range,
      accent = accent,
      contentDescription = label,
    )
  }
}

@Composable
private fun LabeledSliderRow(
  label: String,
  value: Float,
  range: ClosedFloatingPointRange<Float>,
  suffix: String,
  accent: Color = Signal,
  hint: String? = null,
  onChange: (Float) -> Unit,
) {
  Column(modifier = Modifier.fillMaxWidth()) {
    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.SpaceBetween,
      verticalAlignment = Alignment.CenterVertically,
    ) {
      SwissKicker(label)
      Text(
        text = String.format("%+.1f%s", value, suffix),
        style = MaterialTheme.typography.labelSmall,
        textAlign = TextAlign.End,
        color = Ink,
        maxLines = 1,
        softWrap = false,
        modifier = Modifier.widthIn(min = 60.dp),
      )
    }
    if (hint != null) {
      Spacer(Modifier.height(2.dp))
      Text(hint, style = MaterialTheme.typography.bodySmall, color = InkMute)
    }
    SwissSlider(
      value = value,
      onValueChange = onChange,
      valueRange = range,
      accent = accent,
      contentDescription = label,
    )
  }
}

private enum class EqFilterKind { Peak, LowShelf, HighShelf }

// Analytical RBJ biquad magnitude squared |H(e^{jw})|^2 matching Desktop Peace EQ
private fun evalBiquadMagSq(
  ft: EqFilterKind,
  fs: Double,
  centerHz: Double,
  q: Double,
  gainDb: Double,
  evalHz: Double,
): Double {
  if (centerHz >= fs * 0.48 || abs(gainDb) < 0.01) return 1.0
  val w0 = 2.0 * PI * centerHz / fs
  val cw = cos(w0)
  val sw = sin(w0)
  val qClamped = q.coerceIn(0.1, 18.0)
  val alpha = sw / (2.0 * qClamped)
  val a = 10.0.pow(gainDb.coerceIn(-24.0, 24.0) / 40.0)

  val b0: Double
  val b1: Double
  val b2: Double
  val a0: Double
  val a1: Double
  val a2: Double

  when (ft) {
    EqFilterKind.Peak -> {
      b0 = 1.0 + alpha * a
      b1 = -2.0 * cw
      b2 = 1.0 - alpha * a
      a0 = 1.0 + alpha / a
      a1 = -2.0 * cw
      a2 = 1.0 - alpha / a
    }
    EqFilterKind.LowShelf -> {
      val tsa = 2.0 * sqrt(a) * alpha
      b0 = a * ((a + 1.0) - (a - 1.0) * cw + tsa)
      b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cw)
      b2 = a * ((a + 1.0) - (a - 1.0) * cw - tsa)
      a0 = (a + 1.0) + (a - 1.0) * cw + tsa
      a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cw)
      a2 = (a + 1.0) + (a - 1.0) * cw - tsa
    }
    EqFilterKind.HighShelf -> {
      val tsa = 2.0 * sqrt(a) * alpha
      b0 = a * ((a + 1.0) + (a - 1.0) * cw + tsa)
      b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cw)
      b2 = a * ((a + 1.0) + (a - 1.0) * cw - tsa)
      a0 = (a + 1.0) - (a - 1.0) * cw + tsa
      a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cw)
      a2 = (a + 1.0) - (a - 1.0) * cw - tsa
    }
  }

  val invA0 = 1.0 / a0.coerceAtLeast(1e-12)
  val nb0 = b0 * invA0
  val nb1 = b1 * invA0
  val nb2 = b2 * invA0
  val na1 = a1 * invA0
  val na2 = a2 * invA0

  val w = 2.0 * PI * evalHz / fs
  val c1 = cos(w)
  val s1 = sin(w)
  val c2 = cos(2.0 * w)
  val s2 = sin(2.0 * w)
  val nr = nb0 + nb1 * c1 + nb2 * c2
  val ni = -(nb1 * s1 + nb2 * s2)
  val dr = 1.0 + na1 * c1 + na2 * c2
  val di = -(na1 * s1 + na2 * s2)
  return (nr * nr + ni * ni) / (dr * dr + di * di).coerceAtLeast(1e-24)
}
