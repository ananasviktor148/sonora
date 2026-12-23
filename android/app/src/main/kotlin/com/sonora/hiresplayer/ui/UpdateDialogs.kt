package com.sonora.hiresplayer.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.sonora.hiresplayer.*
import com.sonora.hiresplayer.ui.theme.*
import java.io.File

private fun friendlyUpdateError(raw: String): String {
  val trimmed = raw.trim()
  return when {
    trimmed.isEmpty() ->
      "Could not reach GitHub Releases. Check your internet connection and tap Retry."
    trimmed.contains("UnknownHost", ignoreCase = true) || trimmed.contains("Unable to resolve host", ignoreCase = true) ->
      "Could not reach GitHub Releases. Check your internet connection and tap Retry."
    trimmed.contains("Timeout", ignoreCase = true) ->
      "Connection timed out while checking for updates. Tap Retry to try again."
    trimmed.contains("Exception", ignoreCase = true) || trimmed.contains("java.", ignoreCase = true) ->
      "Could not complete the update request. Check your connection and tap Retry."
    else -> trimmed
  }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SoftwareUpdatesDialog(
  installedVersion: String,
  state: AndroidUpdateState,
  prefs: UpdatePrefsUi,
  onDismiss: () -> Unit,
  onCheckNow: () -> Unit,
  onDownload: (AndroidReleaseInfo) -> Unit,
  onInstall: (File, AndroidReleaseInfo) -> Unit,
  onSkip: (String) -> Unit,
  onToggleAutoCheck: (Boolean) -> Unit,
  onToggleAutoDownload: (Boolean) -> Unit,
  onOpenPatchNotes: () -> Unit,
  onOpenUrl: (String) -> Unit,
) {
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false),
  ) {
    Column(
      modifier = Modifier
        .fillMaxWidth(0.92f)
        .heightIn(max = 640.dp)
        .clip(RoundedCornerShape(16.dp))
        .background(Surface)
        .border(1.dp, RuleStrong, RoundedCornerShape(16.dp))
        .padding(20.dp),
    ) {
      // Fixed Header
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          text = "SONORA AUTO-UPDATE",
          style = MaterialTheme.typography.labelLarge,
          color = Ink,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        val (badgeTxt, badgeCol) = when (state) {
          is AndroidUpdateState.Idle -> "v$installedVersion" to InkMute
          is AndroidUpdateState.Checking -> "CHECKING…" to Brass
          is AndroidUpdateState.UpToDate -> "UP TO DATE" to Mint
          is AndroidUpdateState.Available -> "v${state.release.version} NEW" to Signal
          is AndroidUpdateState.Downloading -> {
            val pct = state.total?.takeIf { it > 0L }?.let {
              ((state.downloaded.toDouble() / it.toDouble()) * 100.0).coerceIn(0.0, 100.0)
            } ?: 0.0
            String.format("DL %.0f%%", pct) to Brass
          }
          is AndroidUpdateState.ReadyToInstall -> "v${state.release.version} READY" to Mint
          is AndroidUpdateState.Error -> "FAILED" to Alert
        }
        SwissStampTag(badgeTxt, badgeCol, badgeCol)
      }

      Spacer(Modifier.height(10.dp))

      // Scrollable Body so footer actions never clip at font_scale 1.3+
      Column(
        modifier = Modifier
          .weight(1f, fill = false)
          .fillMaxWidth()
          .verticalScroll(rememberScrollState()),
      ) {
        val lastCheckedStr = if (prefs.lastCheckedSecs == 0L) {
          "Never"
        } else {
          val ago = (System.currentTimeMillis() / 1000L - prefs.lastCheckedSecs).coerceAtLeast(0L)
          when {
            ago < 60L -> "Just now"
            ago < 3600L -> "${ago / 60L}m ago"
            ago < 86400L -> "${ago / 3600L}h ago"
            else -> "${ago / 86400L}d ago"
          }
        }
        SwissSubGroup(fillColor = Ground) {
          Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
              text = "INSTALLED · v$installedVersion",
              style = MaterialTheme.typography.labelSmall,
              color = Ink,
              modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(8.dp))
            Text(
              text = "CHECKED · $lastCheckedStr",
              style = MaterialTheme.typography.labelSmall,
              color = InkMute,
            )
          }
        }

        Spacer(Modifier.height(10.dp))

        // Preferences
        SwissSubGroup(fillColor = Well) {
          Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
              .fillMaxWidth()
              .heightIn(min = 48.dp)
              .clip(RoundedCornerShape(4.dp))
              .clickable(role = Role.Checkbox) { onToggleAutoCheck(!prefs.autoCheckEnabled) }
              .semantics(mergeDescendants = true) {
                stateDescription = if (prefs.autoCheckEnabled) "Checked" else "Unchecked"
              }
              .padding(vertical = 4.dp),
          ) {
            Checkbox(
              checked = prefs.autoCheckEnabled,
              onCheckedChange = null,
              colors = CheckboxDefaults.colors(checkedColor = Signal, checkmarkColor = OnSignal),
            )
            Spacer(Modifier.width(10.dp))
            Text(
              text = "Check GitHub Releases automatically on startup",
              style = MaterialTheme.typography.bodyMedium,
              color = Ink,
              modifier = Modifier.weight(1f),
            )
          }
          Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
              .fillMaxWidth()
              .heightIn(min = 48.dp)
              .clip(RoundedCornerShape(4.dp))
              .clickable(enabled = prefs.autoCheckEnabled, role = Role.Checkbox) {
                onToggleAutoDownload(!prefs.autoDownloadApk)
              }
              .semantics(mergeDescendants = true) {
                stateDescription = if (prefs.autoDownloadApk) "Checked" else "Unchecked"
              }
              .padding(vertical = 4.dp),
          ) {
            Checkbox(
              checked = prefs.autoDownloadApk,
              enabled = prefs.autoCheckEnabled,
              onCheckedChange = null,
              colors = CheckboxDefaults.colors(checkedColor = Mint, checkmarkColor = OnSignal),
            )
            Spacer(Modifier.width(10.dp))
            Text(
              text = "Download new ARM64 APK automatically in background",
              style = MaterialTheme.typography.bodyMedium,
              color = if (prefs.autoCheckEnabled) InkDim else InkMute,
              modifier = Modifier.weight(1f),
            )
          }
        }

        Spacer(Modifier.height(12.dp))

        // Live Update Status
        when (state) {
          is AndroidUpdateState.Idle -> {
            Text(
              text = "Tap CHECK NOW to query GitHub Releases for the latest Sonora Android APK.",
              style = MaterialTheme.typography.bodyMedium,
              color = InkDim,
            )
          }
          is AndroidUpdateState.Checking -> {
            Row(verticalAlignment = Alignment.CenterVertically) {
              CircularProgressIndicator(
                modifier = Modifier.size(18.dp),
                strokeWidth = 2.dp,
                color = Signal,
              )
              Spacer(Modifier.width(10.dp))
              Text("Checking GitHub Releases…", style = MaterialTheme.typography.bodyMedium, color = InkDim)
            }
          }
          is AndroidUpdateState.UpToDate -> {
            Text(
              text = "You are running the latest version of Sonora (v${state.latestVersion}).",
              style = MaterialTheme.typography.bodyMedium,
              color = Mint,
            )
          }
          is AndroidUpdateState.Error -> {
            SwissSubGroup(fillColor = Ground, borderColor = Alert) {
              Text(
                text = friendlyUpdateError(state.message),
                style = MaterialTheme.typography.bodyMedium,
                color = Alert,
              )
              Spacer(Modifier.height(10.dp))
              SwissPrimaryButton(
                label = "RETRY CHECK",
                onClick = onCheckNow,
              )
            }
          }
          is AndroidUpdateState.Available,
          is AndroidUpdateState.Downloading,
          is AndroidUpdateState.ReadyToInstall,
          -> {
            val rel = state.releaseOrNull!!
            SwissSubGroup(fillColor = Ground, borderColor = Signal) {
              Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(
                  text = rel.title,
                  style = MaterialTheme.typography.titleSmall,
                  color = Ink,
                  modifier = Modifier.weight(1f),
                )
                if (rel.publishedDate.isNotBlank()) {
                  Spacer(Modifier.width(8.dp))
                  Text(rel.publishedDate, style = MaterialTheme.typography.labelSmall, color = InkMute)
                }
              }
              if (rel.notes.isNotBlank()) {
                Spacer(Modifier.height(8.dp))
                FormattedPatchNotes(rel.notes)
              }

              if (state is AndroidUpdateState.Downloading) {
                Spacer(Modifier.height(10.dp))
                val frac = state.total?.takeIf { it > 0L }?.let {
                  (state.downloaded.toFloat() / it.toFloat()).coerceIn(0f, 1f)
                } ?: 0f
                Box(
                  modifier = Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(SurfaceAlt),
                ) {
                  Box(
                    modifier = Modifier
                      .fillMaxWidth(frac)
                      .fillMaxHeight()
                      .background(Signal),
                  )
                }
                Spacer(Modifier.height(6.dp))
                val progText = if (state.total != null && state.total > 0L) {
                  "Downloading ${rel.assetName ?: "APK"} · ${SonoraUpdater.formatBytes(state.downloaded)} / ${SonoraUpdater.formatBytes(state.total)}"
                } else {
                  "Downloaded ${SonoraUpdater.formatBytes(state.downloaded)}"
                }
                Text(progText, style = MaterialTheme.typography.labelSmall, color = InkMute)
              }

              Spacer(Modifier.height(12.dp))
              FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
              ) {
                when (state) {
                  is AndroidUpdateState.ReadyToInstall -> {
                    SwissPrimaryButton(
                      label = "INSTALL UPDATE",
                      fillColor = Mint,
                      textColor = OnSignal,
                      onClick = { onInstall(state.apkFile, rel) },
                    )
                  }
                  is AndroidUpdateState.Available -> {
                    if (rel.downloadUrl != null) {
                      val dlLabel = rel.assetSize?.let { "DOWNLOAD (${SonoraUpdater.formatBytes(it)})" }
                        ?: "DOWNLOAD APK"
                      SwissPrimaryButton(label = dlLabel, onClick = { onDownload(rel) })
                    }
                    SwissGhostButton("SKIP v${rel.version}", onClick = { onSkip(rel.version) })
                  }
                  else -> {}
                }
                SwissGhostButton("GITHUB", onClick = { onOpenUrl(rel.htmlUrl) })
              }
            }
          }
        }
      }

      Spacer(Modifier.height(12.dp))
      SwissHairline()
      Spacer(Modifier.height(10.dp))

      // Fixed Footer
      FlowRow(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        if (!state.isBusy) {
          SwissSecondaryButton("CHECK NOW", onClick = onCheckNow, accent = Signal)
        }
        SwissGhostButton("PATCH NOTES", onClick = {
          onDismiss()
          onOpenPatchNotes()
        })
        SwissGhostButton("ALL RELEASES", onClick = { onOpenUrl(SonoraUpdater.GITHUB_RELEASES_PAGE) })
        SwissGhostButton("CLOSE", onClick = onDismiss)
      }
    }
  }
}

@Composable
fun PatchNotesDialog(
  data: PatchNotesDialogData,
  onDismiss: () -> Unit,
  onOpenGitHub: () -> Unit,
) {
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false),
  ) {
    Column(
      modifier = Modifier
        .fillMaxWidth(0.92f)
        .fillMaxHeight(0.80f)
        .clip(RoundedCornerShape(16.dp))
        .background(Surface)
        .border(1.dp, RuleStrong, RoundedCornerShape(16.dp))
        .padding(20.dp),
    ) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          text = "PATCH NOTES · UPDATED",
          style = MaterialTheme.typography.labelLarge,
          color = Ink,
          modifier = Modifier.weight(1f),
        )
        SwissStampTag("v${data.version}", Signal, Signal)
      }

      Spacer(Modifier.height(6.dp))
      Text(
        text = data.title,
        style = MaterialTheme.typography.headlineSmall,
        color = Ink,
      )

      Spacer(Modifier.height(12.dp))

      Column(
        modifier = Modifier
          .weight(1f)
          .fillMaxWidth()
          .clip(RoundedCornerShape(6.dp))
          .background(Ground)
          .border(1.dp, Rule, RoundedCornerShape(6.dp))
          .verticalScroll(rememberScrollState())
          .padding(14.dp),
      ) {
        FormattedPatchNotes(data.notes)
      }

      Spacer(Modifier.height(12.dp))
      SwissHairline()
      Spacer(Modifier.height(10.dp))

      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
      ) {
        SwissGhostButton("VIEW ON GITHUB", onClick = onOpenGitHub)
        SwissPrimaryButton("GOT IT", onClick = onDismiss)
      }
    }
  }
}

@Composable
private fun FormattedPatchNotes(notes: String) {
  Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
    notes.lines().forEach { raw ->
      val line = raw.trim()
      if (line.isEmpty()) {
        Spacer(Modifier.height(2.dp))
      } else if (line.startsWith("### ")) {
        Text(
          text = line.removePrefix("### ").uppercase(),
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          color = Ink,
        )
      } else if (line.startsWith("## ")) {
        Text(
          text = line.removePrefix("## ").uppercase(),
          style = MaterialTheme.typography.labelMedium,
          fontWeight = FontWeight.Bold,
          color = Signal,
        )
      } else if (line.startsWith("- ") || line.startsWith("* ")) {
        val bullet = line.drop(2)
        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
          Box(
            modifier = Modifier
              .padding(top = 7.dp, end = 8.dp)
              .size(5.dp)
              .clip(RoundedCornerShape(1.dp))
              .background(Signal),
          )
          val annotated = buildAnnotatedString {
            if (bullet.startsWith("**")) {
              val endIdx = bullet.indexOf("**", startIndex = 2)
              if (endIdx > 2) {
                withStyle(SpanStyle(fontWeight = FontWeight.SemiBold, color = Ink)) {
                  append(bullet.substring(2, endIdx))
                }
                withStyle(SpanStyle(color = InkDim)) {
                  append(bullet.substring(endIdx + 2))
                }
              } else {
                append(bullet)
              }
            } else {
              append(bullet)
            }
          }
          Text(
            text = annotated,
            style = MaterialTheme.typography.bodyMedium,
            color = InkDim,
            modifier = Modifier.weight(1f),
          )
        }
      } else {
        Text(line, style = MaterialTheme.typography.bodyMedium, color = InkDim)
      }
    }
  }
}
