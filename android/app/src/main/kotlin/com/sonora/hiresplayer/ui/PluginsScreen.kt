package com.sonora.hiresplayer.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.sonora.hiresplayer.PluginEntryUi
import com.sonora.hiresplayer.PluginsSnapshotUi
import com.sonora.hiresplayer.ui.theme.*
import kotlin.math.round

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PluginsScreen(
  plugins: PluginsSnapshotUi,
  onReload: () -> Unit,
  onInstallStarterPack: () -> Unit,
  onImportJson: () -> Unit,
  onToggleEnabled: (String, Boolean) -> Unit,
  onSetParam: (String, String, Float) -> Unit,
  onMovePlugin: (String, Int) -> Unit,
  onResetParams: (String) -> Unit,
  onDeletePlugin: (String) -> Unit,
) {
  Column(
    modifier = Modifier
      .fillMaxSize()
      .verticalScroll(rememberScrollState())
      .padding(horizontal = 16.dp, vertical = 12.dp),
    verticalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    SwissModuleCard(index = "01", title = "CUSTOM PLUGIN HOST · 64-BIT DSP & EXTENSIONS") {
      Text(
        text = "Load self-contained plugin manifests (manifest.json) for real-time 64-bit DSP graphs, native .so processors, and playback hooks.",
        fontSize = 12.sp,
        color = InkDim,
      )
      Spacer(Modifier.height(10.dp))

      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        StatusBadge("INSTALLED · ${plugins.plugins.size}", InkDim)
        StatusBadge(
          "ACTIVE DSP · ${plugins.activeDspCount}",
          if (plugins.activeDspCount > 0) Mint else InkMute,
        )
        StatusBadge(
          "ACTIVE EXT · ${plugins.activeExtCount}",
          if (plugins.activeExtCount > 0) Mint else InkMute,
        )
      }

      Spacer(Modifier.height(12.dp))

      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        SwissGhostButton("↻ RELOAD", onClick = onReload)
        SwissPrimaryButton("+ STUDIO PACK", onClick = onInstallStarterPack, fillColor = Signal)
        SwissGhostButton("+ IMPORT JSON", onClick = onImportJson)
      }
    }

    SwissModuleCard(index = "02", title = "INSTALLED PLUGINS · SIGNAL INSERT ORDER") {
      if (plugins.plugins.isEmpty()) {
        Text(
          text = "No plugins installed yet. Tap '+ STUDIO PACK' to install 3 ready-to-use editable plugins, or import a custom manifest.json.",
          fontSize = 12.sp,
          color = InkDim,
        )
      } else {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
          plugins.plugins.forEachIndexed { idx, plugin ->
            PluginRackCard(
              index = idx,
              total = plugins.plugins.size,
              plugin = plugin,
              onToggleEnabled = { onToggleEnabled(plugin.id, !plugin.enabled) },
              onSetParam = { paramId, v -> onSetParam(plugin.id, paramId, v) },
              onMoveUp = { onMovePlugin(plugin.id, -1) },
              onMoveDown = { onMovePlugin(plugin.id, 1) },
              onResetParams = { onResetParams(plugin.id) },
              onDelete = { onDeletePlugin(plugin.id) },
            )
          }
        }
      }
    }

    if (plugins.hookLogs.isNotEmpty()) {
      SwissModuleCard(index = "03", title = "RECENT EXTENSION HOOK ACTIVITY") {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
          plugins.hookLogs.takeLast(8).reversed().forEach { line ->
            Text(
              text = line,
              fontFamily = TechnicalMono,
              fontSize = 10.sp,
              color = InkDim,
            )
          }
        }
      }
    }

    Spacer(Modifier.height(12.dp))
  }
}

@Composable
private fun StatusBadge(text: String, color: androidx.compose.ui.graphics.Color) {
  Box(
    modifier = Modifier
      .clip(RoundedCornerShape(3.dp))
      .background(Ground)
      .border(1.dp, Rule, RoundedCornerShape(3.dp))
      .padding(horizontal = 8.dp, vertical = 4.dp),
  ) {
    Text(
      text = text,
      fontFamily = TechnicalMono,
      fontSize = 9.5.sp,
      fontWeight = FontWeight.Bold,
      color = color,
    )
  }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PluginRackCard(
  index: Int,
  total: Int,
  plugin: PluginEntryUi,
  onToggleEnabled: () -> Unit,
  onSetParam: (String, Float) -> Unit,
  onMoveUp: () -> Unit,
  onMoveDown: () -> Unit,
  onResetParams: () -> Unit,
  onDelete: () -> Unit,
) {
  val isErr = !plugin.error.isNullOrBlank()
  val borderColor = when {
    isErr -> Alert
    plugin.enabled -> Mint
    else -> Rule
  }

  Column(
    modifier = Modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(6.dp))
      .background(Ground)
      .border(1.dp, borderColor, RoundedCornerShape(6.dp))
      .padding(12.dp),
  ) {
    Row(
      modifier = Modifier.fillMaxWidth(),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(
        text = String.format("%02d", index + 1),
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        color = InkMute,
      )
      Spacer(Modifier.width(8.dp))
      Column(modifier = Modifier.weight(1f)) {
        Text(
          text = plugin.name,
          fontSize = 13.5.sp,
          fontWeight = FontWeight.Bold,
          color = Ink,
        )
        Text(
          text = "v${plugin.version} · ${plugin.author} · ${plugin.kindBadge}",
          fontFamily = TechnicalMono,
          fontSize = 9.5.sp,
          color = InkMute,
        )
      }
      SwissToggleChip(
        label = if (plugin.enabled) "ACTIVE" else "BYPASSED",
        selected = plugin.enabled,
        accent = Mint,
        onClick = { if (!isErr) onToggleEnabled() },
      )
    }

    if (plugin.description.isNotBlank()) {
      Spacer(Modifier.height(6.dp))
      Text(
        text = plugin.description,
        fontSize = 11.5.sp,
        color = InkDim,
      )
    }

    Spacer(Modifier.height(4.dp))
    Text(
      text = plugin.capabilitiesSummary,
      fontFamily = TechnicalMono,
      fontSize = 9.5.sp,
      color = InkMute,
    )

    if (isErr) {
      Spacer(Modifier.height(6.dp))
      Text(
        text = "ERROR · ${plugin.error}",
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        color = Alert,
      )
    }

    Spacer(Modifier.height(8.dp))
    FlowRow(
      horizontalArrangement = Arrangement.spacedBy(6.dp),
      verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
      if (index > 0) SwissGhostButton("↑ UP", onClick = onMoveUp)
      if (index + 1 < total) SwissGhostButton("↓ DOWN", onClick = onMoveDown)
      if (plugin.parameters.isNotEmpty()) SwissGhostButton("RESET", onClick = onResetParams)
      SwissGhostButton("REMOVE", onClick = onDelete)
    }

    if (plugin.parameters.isNotEmpty() && !isErr) {
      Spacer(Modifier.height(10.dp))
      SwissHairline()
      Spacer(Modifier.height(8.dp))
      Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        plugin.parameters.forEach { param ->
          var localVal by remember(plugin.id, param.id, param.value) { mutableFloatStateOf(param.value) }
          Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Text(
              text = param.label.uppercase(),
              fontFamily = TechnicalMono,
              fontSize = 9.5.sp,
              color = InkDim,
              modifier = Modifier.weight(1f),
            )
            val valStr = if (param.step >= 1f) {
              "${round(localVal).toInt()} ${param.unit}".trim()
            } else {
              String.format("%.1f %s", localVal, param.unit).trim()
            }
            Text(
              text = valStr,
              fontFamily = TechnicalMono,
              fontSize = 10.sp,
              fontWeight = FontWeight.Bold,
              color = Ink,
            )
          }
          Slider(
            value = localVal.coerceIn(param.min, param.max),
            onValueChange = { v ->
              localVal = v
              onSetParam(param.id, v)
            },
            valueRange = param.min..param.max,
            colors = SliderDefaults.colors(
              thumbColor = Signal,
              activeTrackColor = Signal,
              inactiveTrackColor = Rule,
            ),
          )
        }
      }
    }
  }
}
