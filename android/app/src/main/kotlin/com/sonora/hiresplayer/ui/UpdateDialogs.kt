package com.sonora.hiresplayer.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.sonora.hiresplayer.*
import com.sonora.hiresplayer.ui.theme.*
import java.io.File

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
        .clip(RoundedCornerShape(8.dp))
        .background(Surface)
        .border(1.dp, RuleStrong, RoundedCornerShape(8.dp))
        .padding(16.dp),
    ) {
      // Header
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          text = "SONORA AUTO-UPDATE",
          fontFamily = TechnicalMono,
          fontSize = 12.sp,
          fontWeight = FontWeight.Bold,
          color = Ink,
          modifier = Modifier.weight(1f),
        )
        val (badgeTxt, badgeCol) = when (state) {
          is AndroidUpdateState.Idle -> "v$installedVersion" to InkMute
          is AndroidUpdateState.Checking -> "CHECKING…" to Brass
          is AndroidUpdateState.UpToDate -> "UP TO DATE" to Mint
          is AndroidUpdateState.Available -> "v${state.release.version} AVAILABLE" to Signal
          is AndroidUpdateState.Downloading -> {
            val pct = state.total?.takeIf { it > 0L }?.let {
              ((state.downloaded.toDouble() / it.toDouble()) * 100.0).coerceIn(0.0, 100.0)
            } ?: 0.0
            String.format("DOWNLOADING %.0f%%", pct) to Brass
          }
          is AndroidUpdateState.ReadyToInstall -> "v${state.release.version} READY" to Mint
          is AndroidUpdateState.Error -> "CHECK FAILED" to Alert
        }
        SwissStampTag(badgeTxt, badgeCol, badgeCol)
      }

      Spacer(Modifier.height(10.dp))

      // Installed metadata strip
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
            fontFamily = TechnicalMono,
            fontSize = 10.sp,
            color = Ink,
            modifier = Modifier.weight(1f),
          )
          Text(
            text = "CHECKED · $lastCheckedStr",
            fontFamily = TechnicalMono,
            fontSize = 9.5.sp,
            color = InkMute,
          )
        }
      }

      Spacer(Modifier.height(10.dp))

      // Preferences
      SwissSubGroup(fillColor = Well) {
        Row(verticalAlignment = Alignment.CenterVertically) {
          Checkbox(
            checked = prefs.autoCheckEnabled,
            onCheckedChange = onToggleAutoCheck,
            colors = CheckboxDefaults.colors(checkedColor = Signal),
          )
          Text("Check GitHub Releases automatically on startup", fontSize = 12.sp, color = Ink)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
          Checkbox(
            checked = prefs.autoDownloadApk,
            enabled = prefs.autoCheckEnabled,
            onCheckedChange = onToggleAutoDownload,
            colors = CheckboxDefaults.colors(checkedColor = Mint),
          )
          Text("Download new ARM64 APK automatically in background", fontSize = 12.sp, color = InkDim)
        }
      }

      Spacer(Modifier.height(12.dp))

      // Live Update Status
      when (state) {
        is AndroidUpdateState.Idle -> {
          Text(
            text = "Tap CHECK NOW to query GitHub Releases for the latest Sonora Android APK.",
            fontSize = 12.sp,
            color = InkDim,
          )
        }
        is AndroidUpdateState.Checking -> {
          Row(verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(
              modifier = Modifier.size(16.dp),
              strokeWidth = 2.dp,
              color = Signal,
            )
            Spacer(Modifier.width(10.dp))
            Text("Querying GitHub Releases…", fontSize = 12.sp, color = InkDim)
          }
        }
        is AndroidUpdateState.UpToDate -> {
          Text(
            text = "You are running the latest version of Sonora (v${state.latestVersion}).",
            fontSize = 12.sp,
            color = Mint,
          )
        }
        is AndroidUpdateState.Error -> {
          Text(
            text = "Update check failed: ${state.message}",
            fontSize = 12.sp,
            color = Alert,
          )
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
                fontSize = 12.5.sp,
                fontWeight = FontWeight.Bold,
                color = Ink,
                modifier = Modifier.weight(1f),
              )
              if (rel.publishedDate.isNotBlank()) {
                Text(rel.publishedDate, fontFamily = TechnicalMono, fontSize = 9.5.sp, color = InkMute)
              }
            }
            if (rel.notes.isNotBlank()) {
              Spacer(Modifier.height(6.dp))
              Column(
                modifier = Modifier
                  .fillMaxWidth()
                  .heightIn(max = 140.dp)
                  .verticalScroll(rememberScrollState()),
              ) {
                FormattedPatchNotes(rel.notes)
              }
            }

            if (state is AndroidUpdateState.Downloading) {
              Spacer(Modifier.height(8.dp))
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
              Spacer(Modifier.height(4.dp))
              val progText = if (state.total != null && state.total > 0L) {
                "Downloading ${rel.assetName ?: "APK"} · ${SonoraUpdater.formatBytes(state.downloaded)} / ${SonoraUpdater.formatBytes(state.total)}"
              } else {
                "Downloaded ${SonoraUpdater.formatBytes(state.downloaded)}"
              }
              Text(progText, fontFamily = TechnicalMono, fontSize = 9.5.sp, color = InkMute)
            }

            Spacer(Modifier.height(10.dp))
            FlowRow(
              horizontalArrangement = Arrangement.spacedBy(8.dp),
              verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
              when (state) {
                is AndroidUpdateState.ReadyToInstall -> {
                  SwissPrimaryButton(
                    label = "INSTALL UPDATE",
                    fillColor = Mint,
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

      Spacer(Modifier.height(14.dp))
      SwissHairline()
      Spacer(Modifier.height(10.dp))

      // Footer
      FlowRow(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        if (!state.isBusy) {
          SwissSecondaryButton("↻ CHECK NOW", onClick = onCheckNow, accent = Signal)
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
        .fillMaxHeight(0.76f)
        .clip(RoundedCornerShape(8.dp))
        .background(Surface)
        .border(1.dp, RuleStrong, RoundedCornerShape(8.dp))
        .padding(16.dp),
    ) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          text = "PATCH NOTES · UPDATED",
          fontFamily = TechnicalMono,
          fontSize = 11.5.sp,
          fontWeight = FontWeight.Bold,
          color = Ink,
          modifier = Modifier.weight(1f),
        )
        SwissStampTag("v${data.version}", Signal, Signal)
      }

      Spacer(Modifier.height(6.dp))
      Text(
        text = data.title,
        fontFamily = EditorialSerif,
        fontSize = 19.sp,
        lineHeight = 24.sp,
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
          fontFamily = TechnicalMono,
          fontSize = 10.sp,
          fontWeight = FontWeight.Bold,
          color = Ink,
        )
      } else if (line.startsWith("## ")) {
        Text(
          text = line.removePrefix("## ").uppercase(),
          fontFamily = TechnicalMono,
          fontSize = 10.5.sp,
          fontWeight = FontWeight.Bold,
          color = Signal,
        )
      } else if (line.startsWith("- ") || line.startsWith("* ")) {
        val bullet = line.drop(2)
        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
          Text("▪", fontSize = 10.sp, color = Signal, modifier = Modifier.padding(end = 7.dp, top = 2.dp))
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
            fontSize = 12.sp,
            lineHeight = 17.sp,
            color = InkDim,
            modifier = Modifier.weight(1f),
          )
        }
      } else {
        Text(line, fontSize = 12.sp, lineHeight = 17.sp, color = InkDim)
      }
    }
  }
}
