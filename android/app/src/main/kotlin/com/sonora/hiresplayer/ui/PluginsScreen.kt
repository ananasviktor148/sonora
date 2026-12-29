package com.sonora.hiresplayer.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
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
  onGrantConsentAndEnable: (String) -> Unit,
  onSetParam: (String, String, Float) -> Unit,
  onMovePlugin: (String, Int) -> Unit,
  onResetParams: (String) -> Unit,
  onDeletePlugin: (String) -> Unit,
) {
  var showHelp by remember { mutableStateOf(false) }
  var pendingDelete by remember { mutableStateOf<PluginEntryUi?>(null) }
  var pendingConsent by remember { mutableStateOf<PluginEntryUi?>(null) }

  Column(
    modifier = Modifier
      .fillMaxSize()
      .verticalScroll(rememberScrollState())
      .padding(horizontal = 20.dp, vertical = 14.dp),
    verticalArrangement = Arrangement.spacedBy(20.dp),
  ) {
    SwissModuleCard(
      index = "01",
      title = "CUSTOM PLUGIN HOST · 64-BIT DSP & EXTENSIONS",
      headerAction = {
        AtelierIconButton(
          icon = SonoraIconHelp,
          contentDescription = "Help for Custom Plugins",
          onClick = { showHelp = true },
          tint = InkDim,
          borderColor = null,
          iconSize = 18,
        )
      },
    ) {
      Text(
        text = "Load self-contained plugin manifests (manifest.json) for real-time 64-bit DSP graphs, native .so processors, and playback hooks.",
        style = MaterialTheme.typography.bodyMedium,
        color = InkDim,
      )
      Spacer(Modifier.height(14.dp))

      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(10.dp),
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

      Spacer(Modifier.height(16.dp))

      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        ReloadPluginsButton(onClick = onReload)
        SwissPrimaryButton("+ STUDIO PACK", onClick = onInstallStarterPack, fillColor = Signal)
        SwissGhostButton("+ IMPORT JSON", onClick = onImportJson)
      }
    }

    SwissModuleCard(index = "02", title = "INSTALLED PLUGINS · SIGNAL INSERT ORDER") {
      if (plugins.plugins.isEmpty()) {
        Text(
          text = "No plugins installed yet. Tap '+ STUDIO PACK' to install 3 ready-to-use editable plugins, or import a custom manifest.json.",
          style = MaterialTheme.typography.bodyMedium,
          color = InkDim,
        )
      } else {
        Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
          plugins.plugins.forEachIndexed { idx, plugin ->
            PluginRackCard(
              index = idx,
              total = plugins.plugins.size,
              plugin = plugin,
              onToggleEnabled = {
                if (!plugin.enabled && plugin.requiresConsent && !plugin.consentOk) {
                  pendingConsent = plugin
                } else {
                  onToggleEnabled(plugin.id, !plugin.enabled)
                }
              },
              onSetParam = { paramId, v -> onSetParam(plugin.id, paramId, v) },
              onMoveUp = { onMovePlugin(plugin.id, -1) },
              onMoveDown = { onMovePlugin(plugin.id, 1) },
              onResetParams = { onResetParams(plugin.id) },
              onDelete = { pendingDelete = plugin },
            )
          }
        }
      }
    }

    if (plugins.hookLogs.isNotEmpty()) {
      SwissModuleCard(index = "03", title = "RECENT EXTENSION HOOK ACTIVITY") {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
          plugins.hookLogs.takeLast(8).reversed().forEach { line ->
            Text(
              text = line,
              style = MaterialTheme.typography.labelSmall,
              fontWeight = FontWeight.Normal,
              color = InkDim,
            )
          }
        }
      }
    }

    Spacer(Modifier.height(12.dp))
  }

  pendingConsent?.let { plugin ->
    SwissConfirmDialog(
      title = "Enable Plugin?",
      message = plugin.consentExplanation.ifBlank {
        "This plugin can load native code, run commands, or send playback metadata to a webhook. Enable it only if you trust the source."
      },
      confirmLabel = "ENABLE",
      destructive = false,
      onConfirm = {
        pendingConsent = null
        onGrantConsentAndEnable(plugin.id)
      },
      onDismiss = { pendingConsent = null },
    )
  }

  pendingDelete?.let { plugin ->
    SwissConfirmDialog(
      title = "Remove Plugin?",
      message = "Remove \"${plugin.name}\" from your plugin rack? You can re-import its manifest.json or reinstall the Studio Pack anytime.",
      confirmLabel = "REMOVE",
      destructive = true,
      onConfirm = {
        pendingDelete = null
        onDeletePlugin(plugin.id)
      },
      onDismiss = { pendingDelete = null },
    )
  }

  if (showHelp) {
    SwissHelpBottomSheet(
      title = "Custom Plugin Host",
      items = listOf(
        "Manifest.json DSP Graphs" to
          "Sonora plugins are defined by a portable manifest.json that declares real-time 64-bit audio DSP nodes, parameter ranges, optional native .so libraries, and playback hooks.",
        "Signal Insert Order" to
          "Active DSP plugins run top-to-bottom in the rack order listed below. Use the Up and Down buttons on each rack card to place shaping filters before or after saturation and dynamics.",
        "Starter Studio Pack" to
          "Tap + STUDIO PACK to install 3 ready-to-use editable plugins immediately. You can tweak their live parameters, reorder them, or use their manifests as templates for your own.",
      ),
      onDismiss = { showHelp = false },
    )
  }
}

@Composable
private fun ReloadPluginsButton(onClick: () -> Unit) {
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    interactionSource = interactionSource,
    shape = RoundedCornerShape(6.dp),
    color = Color.Transparent,
    border = BorderStroke(1.dp, Rule),
    modifier = Modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource),
  ) {
    Row(
      verticalAlignment = Alignment.CenterVertically,
      horizontalArrangement = Arrangement.spacedBy(6.dp),
      modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
      Icon(
        imageVector = SonoraIconRefresh,
        contentDescription = "Reload",
        tint = InkDim,
        modifier = Modifier.size(16.dp),
      )
      Text(
        text = "RELOAD",
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.SemiBold,
        color = InkDim,
        maxLines = 1,
      )
    }
  }
}

@Composable
private fun StatusBadge(text: String, color: Color) {
  Box(
    modifier = Modifier
      .clip(RoundedCornerShape(6.dp))
      .background(Ground)
      .border(1.dp, Rule, RoundedCornerShape(6.dp))
      .padding(horizontal = 8.dp, vertical = 5.dp),
  ) {
    Text(
      text = text,
      style = MaterialTheme.typography.labelSmall,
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
      .clip(RoundedCornerShape(12.dp))
      .background(Ground)
      .border(1.dp, borderColor, RoundedCornerShape(12.dp))
      .padding(16.dp),
  ) {
    Row(
      modifier = Modifier.fillMaxWidth(),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(
        text = String.format("%02d", index + 1),
        style = MaterialTheme.typography.labelSmall,
        color = InkMute,
        maxLines = 1,
        softWrap = false,
        modifier = Modifier.widthIn(min = 24.dp),
      )
      Spacer(Modifier.width(8.dp))
      Column(modifier = Modifier.weight(1f)) {
        Text(
          text = plugin.name,
          style = MaterialTheme.typography.titleMedium,
          fontWeight = FontWeight.Bold,
          color = Ink,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
        Text(
          text = "v${plugin.version} · ${plugin.author} · ${plugin.kindBadge}",
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Normal,
          color = InkMute,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }
      Spacer(Modifier.width(8.dp))
      StablePluginToggleChip(
        label = if (plugin.enabled) "ACTIVE" else "BYPASSED",
        reservedLabels = listOf("BYPASSED", "ACTIVE"),
        selected = plugin.enabled,
        enabled = !isErr,
        accent = Mint,
        onClick = { if (!isErr) onToggleEnabled() },
        modifier = Modifier.widthIn(min = 98.dp),
      )
    }

    if (plugin.description.isNotBlank()) {
      Spacer(Modifier.height(6.dp))
      Text(
        text = plugin.description,
        style = MaterialTheme.typography.bodyMedium,
        color = InkDim,
      )
    }

    Spacer(Modifier.height(4.dp))
    Text(
      text = plugin.capabilitiesSummary,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.Normal,
      color = InkMute,
    )

    if (isErr) {
      Spacer(Modifier.height(6.dp))
      Text(
        text = "ERROR · ${plugin.error}",
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.Bold,
        color = Alert,
      )
    }

    Spacer(Modifier.height(10.dp))
    FlowRow(
      horizontalArrangement = Arrangement.spacedBy(8.dp),
      verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      if (index > 0) {
        AtelierIconButton(
          icon = SonoraIconArrowUp,
          contentDescription = "Move ${plugin.name} earlier in signal order",
          onClick = onMoveUp,
          tint = InkDim,
          borderColor = Rule,
          iconSize = 18,
        )
      }
      if (index + 1 < total) {
        AtelierIconButton(
          icon = SonoraIconArrowDown,
          contentDescription = "Move ${plugin.name} later in signal order",
          onClick = onMoveDown,
          tint = InkDim,
          borderColor = Rule,
          iconSize = 18,
        )
      }
      if (plugin.parameters.isNotEmpty()) {
        SwissGhostButton("RESET", onClick = onResetParams)
      }
      SwissGhostButton("REMOVE", onClick = onDelete, accent = Alert)
    }

    if (plugin.parameters.isNotEmpty() && !isErr) {
      Spacer(Modifier.height(14.dp))
      SwissHairline()
      Spacer(Modifier.height(12.dp))
      Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        plugin.parameters.forEach { param ->
          var displayVal by remember(plugin.id, param.id, param.value) { mutableFloatStateOf(param.value) }
          Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Text(
              text = param.label.uppercase(),
              style = MaterialTheme.typography.labelSmall,
              color = InkDim,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
              modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(8.dp))
            val minStr = if (param.step >= 1f) {
              "${round(param.min).toInt()} ${param.unit}".trim()
            } else {
              String.format("%.1f %s", param.min, param.unit).trim()
            }
            val maxStr = if (param.step >= 1f) {
              "${round(param.max).toInt()} ${param.unit}".trim()
            } else {
              String.format("%.1f %s", param.max, param.unit).trim()
            }
            val valStr = if (param.step >= 1f) {
              "${round(displayVal).toInt()} ${param.unit}".trim()
            } else {
              String.format("%.1f %s", displayVal, param.unit).trim()
            }
            Box(
              contentAlignment = Alignment.CenterEnd,
              modifier = Modifier.widthIn(min = 54.dp),
            ) {
              Text(
                text = minStr,
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                softWrap = false,
                modifier = Modifier
                  .alpha(0f)
                  .clearAndSetSemantics {},
              )
              Text(
                text = maxStr,
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                softWrap = false,
                modifier = Modifier
                  .alpha(0f)
                  .clearAndSetSemantics {},
              )
              Text(
                text = valStr,
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.Bold,
                color = Ink,
                textAlign = TextAlign.End,
                maxLines = 1,
                softWrap = false,
              )
            }
          }
          SwissSlider(
            value = param.value,
            onValueChange = { v ->
              displayVal = v
              onSetParam(param.id, v)
            },
            valueRange = param.min..param.max,
            accent = Signal,
            contentDescription = "${plugin.name} ${param.label}",
          )
        }
      }
    }
  }
}

@Composable
private fun StablePluginToggleChip(
  label: String,
  reservedLabels: List<String>,
  selected: Boolean,
  enabled: Boolean,
  accent: Color,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
) {
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    enabled = enabled,
    interactionSource = interactionSource,
    shape = RoundedCornerShape(6.dp),
    color = if (selected) SurfaceAlt else Ground,
    border = BorderStroke(1.dp, if (selected) accent else Rule),
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = enabled, interactionSource = interactionSource)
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
