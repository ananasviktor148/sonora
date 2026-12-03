package com.sonora.hiresplayer.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.gestures.detectTapGestures
import com.sonora.hiresplayer.*
import com.sonora.hiresplayer.ui.theme.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Calendar
import kotlin.math.max

private enum class MobileWrappedView {
  Folio,
  SyncLedger,
}

@Composable
fun WrappedScreen(
  wrapped: WrappedUiState,
  onSelectPeriod: (String) -> Unit,
  onSetSamplePreview: (Boolean) -> Unit,
  onTriggerSync: (String) -> Unit,
  onToggleAutoSync: () -> Unit,
  onCreateTopPlaylist: () -> Unit,
  onExportJson: () -> Unit,
  onImportJson: () -> Unit,
) {
  val report = wrapped.report
  val sync = wrapped.sync
  val currentYear = remember { Calendar.getInstance().get(Calendar.YEAR) }
  var viewMode by remember { mutableStateOf(MobileWrappedView.Folio) }
  val peersOnline = sync.discoveredPeers.isNotEmpty()

  Column(
    modifier = Modifier
      .fillMaxSize()
      .verticalScroll(rememberScrollState())
      .padding(horizontal = 16.dp, vertical = 14.dp),
    verticalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    // Top Period + View Mode Bar
    Row(
      modifier = Modifier.fillMaxWidth(),
      verticalAlignment = Alignment.CenterVertically,
      horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
      val periods = listOf(
        "90d" to "3M",
        "year" to currentYear.toString(),
        "all" to "ALL",
      )
      periods.forEach { (key, lbl) ->
        SwissToggleChip(
          label = lbl,
          selected = wrapped.periodKey == key,
          accent = Signal,
          onClick = { onSelectPeriod(key) },
        )
      }

      Spacer(Modifier.weight(1f))

      SwissToggleChip(
        label = "FOLIO",
        selected = viewMode == MobileWrappedView.Folio,
        accent = Signal,
        onClick = { viewMode = MobileWrappedView.Folio },
      )
      SwissToggleChip(
        label = if (peersOnline) "SYNC · ON" else "SYNC",
        selected = viewMode == MobileWrappedView.SyncLedger,
        accent = if (peersOnline) Mint else Signal,
        onClick = { viewMode = MobileWrappedView.SyncLedger },
      )
    }

    if (wrapped.edition.editionCode.isNotEmpty()) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        SwissKicker("QUARTERLY EDITION", color = Mint)
        Text(
          text = "${wrapped.edition.editionCode} · ${wrapped.edition.windowBadge}",
          fontFamily = TechnicalMono,
          fontSize = 9.5.sp,
          color = InkMute,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }
    }

    SwissHairline()

    when (viewMode) {
      MobileWrappedView.Folio -> {
        if (report.totalSessions == 0) {
          WrappedEmptyCard(
            periodLabel = report.periodLabel,
            sync = sync,
            onPreviewSample = { onSetSamplePreview(true) },
            onOpenSync = {
              viewMode = MobileWrappedView.SyncLedger
              onTriggerSync("")
            },
            onImportJson = onImportJson,
          )
        } else {
          WrappedStoryFolio(
            report = report,
            onExitSample = { onSetSamplePreview(false) },
            onCreateTopPlaylist = onCreateTopPlaylist,
            onOpenSync = { viewMode = MobileWrappedView.SyncLedger },
          )
        }
      }

      MobileWrappedView.SyncLedger -> {
        WrappedSyncAndLedger(
          report = report,
          sync = sync,
          onTriggerSync = onTriggerSync,
          onToggleAutoSync = onToggleAutoSync,
          onExportJson = onExportJson,
          onImportJson = onImportJson,
        )
      }
    }

    Spacer(Modifier.height(12.dp))
  }
}

@Composable
private fun WrappedEmptyCard(
  periodLabel: String,
  sync: WrappedSyncStatusUi,
  onPreviewSample: () -> Unit,
  onOpenSync: () -> Unit,
  onImportJson: () -> Unit,
) {
  Column(
    modifier = Modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(6.dp))
      .background(Surface)
      .border(1.dp, RuleStrong, RoundedCornerShape(6.dp))
      .drawCornerTicks(RuleStrong)
      .padding(20.dp),
    verticalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
      SwissKicker("SONORA ARCHIVE · STANDBY", color = Signal)
      SwissKicker(periodLabel, color = InkMute)
    }
    Text(
      text = "No listening sessions recorded in this period",
      fontFamily = EditorialSerif,
      fontSize = 23.sp,
      lineHeight = 29.sp,
      color = Ink,
    )
    Text(
      text = "Tracks played for 10+ seconds are logged locally and merged automatically with paired Sonora Desktop or Android devices on your Wi-Fi network.",
      fontFamily = CleanSans,
      fontSize = 12.5.sp,
      lineHeight = 18.sp,
      color = InkDim,
    )

    sync.lanEndpoint?.let { ep ->
      SwissSubGroup(fillColor = Well, borderColor = Rule) {
        Text(
          text = "THIS DECK · ${sync.localDeviceName}",
          fontFamily = TechnicalMono,
          fontSize = 10.sp,
          color = Ink,
        )
        Spacer(Modifier.height(2.dp))
        Text(
          text = "LAN ENDPOINT · $ep",
          fontFamily = TechnicalMono,
          fontSize = 10.sp,
          fontWeight = FontWeight.Bold,
          color = Mint,
        )
      }
    }

    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      SwissSecondaryButton(
        label = "SAMPLE FOLIO",
        onClick = onPreviewSample,
        accent = Signal,
      )
      SwissSecondaryButton(
        label = "SYNC WI-FI",
        onClick = onOpenSync,
      )
      SwissGhostButton(
        label = "IMPORT",
        onClick = onImportJson,
      )
    }
  }
}

@Composable
private fun WrappedStoryFolio(
  report: WrappedReportUi,
  onExitSample: () -> Unit,
  onCreateTopPlaylist: () -> Unit,
  onOpenSync: () -> Unit,
) {
  val pagerState = rememberPagerState(pageCount = { 6 })
  val scope = rememberCoroutineScope()
  var autoAdvance by remember { mutableStateOf(false) }
  var activeProgress by remember { mutableFloatStateOf(1f) }

  LaunchedEffect(autoAdvance, pagerState.currentPage) {
    if (!autoAdvance) {
      activeProgress = 1f
      return@LaunchedEffect
    }
    val stepMs = 70L
    val totalMs = 7000L
    var elapsed = 0L
    while (autoAdvance && elapsed < totalMs) {
      activeProgress = (elapsed.toFloat() / totalMs.toFloat()).coerceIn(0f, 1f)
      delay(stepMs)
      elapsed += stepMs
    }
    if (autoAdvance) {
      if (pagerState.currentPage < 5) {
        pagerState.animateScrollToPage(pagerState.currentPage + 1)
      } else {
        autoAdvance = false
        activeProgress = 1f
      }
    }
  }

  val plateKickers = listOf(
    "CHRONOLOGY // TIME",
    "ROTATION // TRACKS",
    "INDEX // ARTISTS",
    "CATALOG // PRESSINGS",
    "TELEMETRY // FIDELITY",
    "COLOPHON // ARCHIVE",
  )

  if (report.isSample) {
    Row(
      modifier = Modifier
        .fillMaxWidth()
        .clip(RoundedCornerShape(4.dp))
        .background(Well)
        .border(1.dp, Brass.copy(alpha = 0.7f), RoundedCornerShape(4.dp))
        .padding(horizontal = 12.dp, vertical = 8.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(
        text = "ILLUSTRATIVE SAMPLE DATA",
        fontFamily = TechnicalMono,
        fontSize = 9.5.sp,
        fontWeight = FontWeight.Bold,
        color = Brass,
        modifier = Modifier.weight(1f),
      )
      SwissGhostButton("EXIT", onClick = onExitSample)
    }
  }

  Column(
    modifier = Modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(6.dp))
      .background(Surface)
      .border(1.dp, RuleStrong, RoundedCornerShape(6.dp))
      .drawCornerTicks(RuleStrong)
      .padding(16.dp),
    verticalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    // 6-Segment Progress Rail
    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
      for (i in 0 until 6) {
        Box(
          modifier = Modifier
            .weight(1f)
            .height(16.dp)
            .clickable {
              scope.launch { pagerState.animateScrollToPage(i) }
            },
          contentAlignment = Alignment.Center,
        ) {
          Box(
            modifier = Modifier
              .fillMaxWidth()
              .height(3.dp)
              .clip(RoundedCornerShape(1.dp))
              .background(if (i < pagerState.currentPage) Ink else Rule),
          ) {
            if (i == pagerState.currentPage) {
              Box(
                modifier = Modifier
                  .fillMaxHeight()
                  .fillMaxWidth(activeProgress.coerceAtLeast(0.05f))
                  .background(Signal),
              )
            }
          }
        }
      }
    }

    // Meta Header & Controls
    Row(
      modifier = Modifier.fillMaxWidth(),
      verticalAlignment = Alignment.CenterVertically,
      horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
      Text(
        text = "FOLIO 0${pagerState.currentPage + 1} / 06",
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        color = Signal,
      )
      Text(
        text = "· ${plateKickers[pagerState.currentPage]}",
        fontFamily = TechnicalMono,
        fontSize = 9.5.sp,
        color = InkDim,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.weight(1f),
      )
      SwissToggleChip(
        label = if (autoAdvance) "AUTO" else "MANUAL",
        selected = autoAdvance,
        accent = Signal,
        onClick = { autoAdvance = !autoAdvance },
      )
      SwissGhostButton(
        label = "<",
        onClick = {
          if (pagerState.currentPage > 0) {
            scope.launch { pagerState.animateScrollToPage(pagerState.currentPage - 1) }
          }
        },
      )
      SwissGhostButton(
        label = ">",
        onClick = {
          if (pagerState.currentPage < 5) {
            scope.launch { pagerState.animateScrollToPage(pagerState.currentPage + 1) }
          }
        },
      )
    }

    SwissHairline()

    HorizontalPager(
      state = pagerState,
      modifier = Modifier
        .fillMaxWidth()
        .pointerInput(Unit) {
          detectTapGestures { offset ->
            val w = size.width.toFloat()
            if (offset.x < w * 0.22f && pagerState.currentPage > 0) {
              scope.launch { pagerState.animateScrollToPage(pagerState.currentPage - 1) }
            } else if (offset.x > w * 0.78f && pagerState.currentPage < 5) {
              scope.launch { pagerState.animateScrollToPage(pagerState.currentPage + 1) }
            }
          }
        },
      verticalAlignment = Alignment.Top,
    ) { page ->
      Column(
        modifier = Modifier
          .fillMaxWidth()
          .padding(top = 4.dp),
      ) {
        when (page) {
          0 -> PlateChronology(report)
          1 -> PlateTopTracks(report, onCreateTopPlaylist)
          2 -> PlateTopArtists(report)
          3 -> PlateTopAlbums(report)
          4 -> PlateSignalFidelity(report)
          else -> PlateColophon(report, onCreateTopPlaylist, onOpenSync)
        }
      }
    }
  }
}

@Composable
private fun PlateChronology(report: WrappedReportUi) {
  val (heroVal, heroUnit) = if (report.totalSeconds >= 7200.0) {
    String.format("%.1f", report.totalSeconds / 3600.0) to "HOURS ON DECK"
  } else {
    ((report.totalSeconds / 60.0).toInt().coerceAtLeast(1)).toString() to "MINUTES ON DECK"
  }

  Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
    Row(
      verticalAlignment = Alignment.Bottom,
      horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
      Text(
        text = heroVal,
        fontFamily = EditorialSerif,
        fontSize = 46.sp,
        lineHeight = 48.sp,
        color = Ink,
      )
      Column(modifier = Modifier.padding(bottom = 6.dp)) {
        SwissKicker(heroUnit, color = Signal)
        Text(
          text = "${formatDurationEditorial(report.totalSeconds)} · ${report.activeDays} active days",
          fontFamily = TechnicalMono,
          fontSize = 10.sp,
          color = InkDim,
        )
      }
    }

    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
      StatCell("SESSIONS", "${report.qualifyingPlays}", "${report.uniqueTracks} tracks", Modifier.weight(1f))
      StatCell("STREAK", "${report.longestStreakDays}D", report.peakWeekdayLabel, Modifier.weight(1f))
      StatCell("PEAK HR", String.format("%02d:00", report.peakHour), report.chronologyTag, Modifier.weight(1f), Signal)
    }

    SwissKicker("24-HOUR ACTIVITY HORIZON", color = InkMute)
    SwissSubGroup(fillColor = Well, borderColor = Rule) {
      val maxH = max(1.0, report.hourlySeconds.maxOrNull() ?: 1.0)
      Canvas(
        modifier = Modifier
          .fillMaxWidth()
          .height(78.dp),
      ) {
        val w = size.width
        val hgt = size.height - 14f
        drawLine(Rule, Offset(0f, hgt), Offset(w, hgt), strokeWidth = 1f)
        val slot = w / 24f
        val barW = (slot - 3f).coerceAtLeast(2f)
        for (hr in 0 until 24) {
          val secs = report.hourlySeconds.getOrElse(hr) { 0.0 }
          val bx = hr * slot + (slot - barW) * 0.5f
          val bh = if (secs > 0.0) ((secs / maxH).toFloat() * (hgt - 4f)).coerceAtLeast(4f) else 2f
          val col = when {
            hr == report.peakHour && secs > 0.0 -> Signal
            secs > 0.0 -> Ink.copy(alpha = 0.85f)
            else -> Rule
          }
          drawRoundRect(
            color = col,
            topLeft = Offset(bx, hgt - bh),
            size = Size(barW, bh),
            cornerRadius = CornerRadius(1.5f, 1.5f),
          )
        }
      }
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
      ) {
        listOf("00:00", "06:00", "12:00", "18:00", "23:00").forEach { tick ->
          Text(tick, fontFamily = TechnicalMono, fontSize = 9.sp, color = InkMute)
        }
      }
    }
  }
}

@Composable
private fun PlateTopTracks(
  report: WrappedReportUi,
  onCreateTopPlaylist: () -> Unit,
) {
  val top0 = report.topTracks.firstOrNull()
  if (top0 == null) {
    SwissKicker("NO RECORDINGS LOGGED", color = InkMute)
    return
  }

  Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
    SwissSubGroup(fillColor = Well, borderColor = RuleStrong) {
      SwissKicker("NO. 01 · MOST PLAYED RECORDING", color = Signal)
      Spacer(Modifier.height(4.dp))
      Text(
        text = top0.title,
        fontFamily = EditorialSerif,
        fontSize = 22.sp,
        lineHeight = 27.sp,
        color = Ink,
      )
      Spacer(Modifier.height(4.dp))
      Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        Text(
          text = top0.artist,
          fontFamily = CleanSans,
          fontSize = 12.sp,
          color = InkDim,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.weight(1f, fill = false),
        )
        if (top0.specBadge.isNotEmpty()) {
          SwissStampTag(top0.specBadge, InkMute, Rule)
        }
      }
      Spacer(Modifier.height(4.dp))
      Text(
        text = "${top0.playCount} PLAYS · ${formatDurationEditorial(top0.seconds)} (${String.format("%.1f", top0.sharePct)}%)",
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        color = Ink,
      )
    }

    val maxSecs = max(1.0, top0.seconds)
    report.topTracks.drop(1).take(4).forEach { tr ->
      val frac = (tr.seconds / maxSecs).toFloat().coerceIn(0.05f, 1f)
      Row(
        modifier = Modifier
          .fillMaxWidth()
          .clip(RoundedCornerShape(4.dp))
          .background(Well)
          .border(1.dp, Rule, RoundedCornerShape(4.dp))
          .drawBehind {
            drawRect(
              color = Ink.copy(alpha = 0.05f),
              size = Size(size.width * frac, size.height),
            )
          }
          .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          text = String.format("%02d", tr.rank),
          fontFamily = TechnicalMono,
          fontSize = 10.5.sp,
          fontWeight = FontWeight.Bold,
          color = InkMute,
        )
        Spacer(Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
          Text(
            text = tr.title,
            fontFamily = CleanSans,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.SemiBold,
            color = Ink,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
          )
          Text(
            text = if (tr.specBadge.isNotEmpty()) "${tr.artist} · ${tr.specBadge}" else tr.artist,
            fontFamily = TechnicalMono,
            fontSize = 9.5.sp,
            color = InkDim,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
          )
        }
        Spacer(Modifier.width(8.dp))
        Text(
          text = "${tr.playCount}x · ${formatDurationEditorial(tr.seconds)}",
          fontFamily = TechnicalMono,
          fontSize = 10.sp,
          color = InkDim,
        )
      }
    }

    SwissSecondaryButton(
      label = "+ CREATE TOP TRACKS PLAYLIST",
      onClick = onCreateTopPlaylist,
      accent = Signal,
    )
  }
}

@Composable
private fun PlateTopArtists(report: WrappedReportUi) {
  val top0 = report.topArtists.firstOrNull()
  if (top0 == null) {
    SwissKicker("NO ARTISTS LOGGED", color = InkMute)
    return
  }

  Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
    SwissSubGroup(fillColor = Well, borderColor = RuleStrong) {
      SwissKicker("01 · PRIMARY ARTIST", color = Signal)
      Spacer(Modifier.height(4.dp))
      Text(
        text = top0.name,
        fontFamily = EditorialSerif,
        fontSize = 28.sp,
        lineHeight = 33.sp,
        color = Ink,
      )
      Spacer(Modifier.height(8.dp))
      Box(
        modifier = Modifier
          .fillMaxWidth()
          .height(4.dp)
          .background(Rule),
      ) {
        Box(
          modifier = Modifier
            .fillMaxHeight()
            .fillMaxWidth((top0.sharePct / 100f).coerceIn(0.06f, 1f))
            .background(Signal),
        )
      }
      Spacer(Modifier.height(8.dp))
      Text(
        text = "${String.format("%.1f", top0.sharePct)}% OF TIME · ${formatDurationEditorial(top0.seconds)} · ${top0.distinctTracks} TRACKS",
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        color = Ink,
      )
      if (top0.topTrack.isNotEmpty()) {
        Text(
          text = "SIGNATURE · ${top0.topTrack}",
          fontFamily = TechnicalMono,
          fontSize = 9.5.sp,
          color = InkDim,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }
    }

    val rest = report.topArtists.drop(1).take(4)
    rest.chunked(2).forEach { pair ->
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        pair.forEach { a ->
          SwissSubGroup(
            fillColor = Well,
            borderColor = Rule,
            modifier = Modifier.weight(1f),
          ) {
            Row(modifier = Modifier.fillMaxWidth()) {
              Text(
                text = String.format("%02d", a.rank),
                fontFamily = TechnicalMono,
                fontSize = 10.sp,
                fontWeight = FontWeight.Bold,
                color = Signal,
                modifier = Modifier.weight(1f),
              )
              Text(
                text = "${String.format("%.1f", a.sharePct)}%",
                fontFamily = TechnicalMono,
                fontSize = 10.sp,
                color = InkDim,
              )
            }
            Spacer(Modifier.height(3.dp))
            Text(
              text = a.name,
              fontFamily = EditorialSerif,
              fontSize = 15.5.sp,
              color = Ink,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
            )
            Text(
              text = "${formatDurationEditorial(a.seconds)} · ${a.distinctTracks} trk",
              fontFamily = TechnicalMono,
              fontSize = 9.5.sp,
              color = InkMute,
            )
          }
        }
        if (pair.size == 1) Spacer(Modifier.weight(1f))
      }
    }
  }
}

@Composable
private fun PlateTopAlbums(report: WrappedReportUi) {
  if (report.topAlbums.isEmpty()) {
    SwissKicker("NO RELEASES LOGGED", color = InkMute)
    return
  }

  Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
    Row(modifier = Modifier.fillMaxWidth()) {
      SwissKicker("PRESSING / RELEASE CATALOG", color = InkMute, modifier = Modifier.weight(1f))
      SwissKicker("${report.uniqueAlbums} RELEASES", color = InkDim)
    }

    report.topAlbums.take(5).forEach { alb ->
      val isTop = alb.rank == 1
      SwissSubGroup(
        fillColor = Well,
        borderColor = if (isTop) RuleStrong else Rule,
      ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
          Text(
            text = String.format("%02d", alb.rank),
            fontFamily = TechnicalMono,
            fontSize = 11.sp,
            fontWeight = FontWeight.Bold,
            color = if (isTop) Signal else InkMute,
          )
          Spacer(Modifier.width(10.dp))
          Column(modifier = Modifier.weight(1f)) {
            Text(
              text = alb.title,
              fontFamily = EditorialSerif,
              fontSize = if (isTop) 18.sp else 15.sp,
              color = Ink,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
            )
            Text(
              text = alb.artist,
              fontFamily = TechnicalMono,
              fontSize = 9.5.sp,
              color = InkDim,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
            )
          }
          Spacer(Modifier.width(8.dp))
          Column(horizontalAlignment = Alignment.End) {
            Text(
              text = formatDurationEditorial(alb.seconds),
              fontFamily = TechnicalMono,
              fontSize = 10.sp,
              fontWeight = FontWeight.Bold,
              color = if (isTop) Ink else InkDim,
            )
            Text(
              text = "${alb.distinctTracks} TRK · ${String.format("%.1f", alb.sharePct)}%",
              fontFamily = TechnicalMono,
              fontSize = 9.sp,
              color = InkMute,
            )
          }
        }
      }
    }
  }
}

@Composable
private fun PlateSignalFidelity(report: WrappedReportUi) {
  val fid = report.fidelity
  val segments = listOf(
    Triple("DSD", fid.dsdPct to fid.dsdSecs, Brass),
    Triple("HI-RES", fid.hiresPct to fid.hiresLosslessSecs, Signal),
    Triple("CD", fid.cdPct to fid.cdLosslessSecs, Mint),
    Triple("STD", fid.lossyPct to fid.standardLossySecs, InkMute),
  )

  Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
    Row(
      verticalAlignment = Alignment.Bottom,
      horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
      Text(
        text = "${fid.losslessTotalPct.toInt()}%",
        fontFamily = EditorialSerif,
        fontSize = 40.sp,
        lineHeight = 42.sp,
        color = Ink,
      )
      Column(modifier = Modifier.padding(bottom = 4.dp)) {
        SwissKicker("LOSSLESS SIGNAL RATIO", color = Mint)
        Text(
          text = "1-bit DSD, Hi-Res PCM, Redbook, and standard streams",
          fontFamily = CleanSans,
          fontSize = 11.sp,
          color = InkDim,
        )
      }
    }

    SwissSubGroup(fillColor = Well, borderColor = Rule) {
      Canvas(
        modifier = Modifier
          .fillMaxWidth()
          .height(16.dp),
      ) {
        drawRect(color = Ground, size = size)
        val active = segments.filter { it.second.first > 0.2f }
        if (active.isNotEmpty()) {
          val gap = 3f
          val gaps = gap * (active.size - 1).coerceAtLeast(0)
          val usable = (size.width - gaps).coerceAtLeast(1f)
          val sum = active.sumOf { it.second.first.toDouble() }.toFloat().coerceAtLeast(1f)
          var x = 0f
          active.forEachIndexed { idx, seg ->
            val w = if (idx == active.lastIndex) (size.width - x).coerceAtLeast(2f)
            else (usable * (seg.second.first / sum)).coerceAtLeast(4f)
            drawRoundRect(
              color = seg.third,
              topLeft = Offset(x, 0f),
              size = Size(w, size.height),
              cornerRadius = CornerRadius(2f, 2f),
            )
            x += w + gap
          }
        }
      }
      Spacer(Modifier.height(8.dp))
      segments.chunked(2).forEach { pair ->
        Row(
          modifier = Modifier.fillMaxWidth(),
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          pair.forEach { (lbl, pairVal, col) ->
            Row(
              modifier = Modifier.weight(1f),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Box(modifier = Modifier.size(8.dp).background(col, RoundedCornerShape(1.dp)))
              Spacer(Modifier.width(6.dp))
              Text(
                text = "$lbl ${pairVal.first.toInt()}% (${formatDurationEditorial(pairVal.second)})",
                fontFamily = TechnicalMono,
                fontSize = 9.5.sp,
                color = if (pairVal.first > 0.1f) Ink else InkMute,
              )
            }
          }
        }
        Spacer(Modifier.height(3.dp))
      }
    }

    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      StatCell("PEAK MASTER", fid.peakSourceSpec, "Source resolution", Modifier.weight(1f))
      StatCell("PEAK OUTPUT", fid.peakOutputLabel, "DAC clock stage", Modifier.weight(1f), Signal)
    }
    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      StatCell(
        "BIT-PERFECT",
        "${fid.bitPerfectPct.toInt()}%",
        "Upsampled ${fid.upsampledPct.toInt()}% · EQ ${fid.eqActivePct.toInt()}%",
        Modifier.weight(1f),
        Mint,
      )
      StatCell("OUTPUT", fid.primaryDac, "Primary endpoint", Modifier.weight(1f))
    }
  }
}

@Composable
private fun PlateColophon(
  report: WrappedReportUi,
  onCreateTopPlaylist: () -> Unit,
  onOpenSync: () -> Unit,
) {
  Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
    SwissSubGroup(fillColor = Well, borderColor = RuleStrong) {
      SwissKicker(report.archetypeCode, color = Signal)
      Spacer(Modifier.height(4.dp))
      Text(
        text = report.archetypeTitle,
        fontFamily = EditorialSerif,
        fontSize = 22.sp,
        lineHeight = 27.sp,
        color = Ink,
      )
      Spacer(Modifier.height(4.dp))
      Text(
        text = report.archetypeNote,
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        lineHeight = 14.sp,
        color = InkDim,
      )
    }

    val topArtist = report.topArtists.firstOrNull()?.name ?: "—"
    val topTrack = report.topTracks.firstOrNull()?.title ?: "—"
    val topAlbum = report.topAlbums.firstOrNull()?.title ?: "—"
    val devSummary = if (report.devicesMerged.isEmpty()) "Local Deck"
    else report.devicesMerged.joinToString(" + ") { "${it.platform.uppercase()} (${it.eventCount})" }

    SwissSubGroup(fillColor = Well, borderColor = Rule) {
      ColophonLine("RUNTIME", "${formatDurationEditorial(report.totalSeconds)} (${report.qualifyingPlays} plays)")
      ColophonLine("TOP ARTIST", topArtist)
      ColophonLine("TOP TRACK", topTrack)
      ColophonLine("TOP PRESSING", topAlbum)
      ColophonLine("FIDELITY", "${report.fidelity.losslessTotalPct.toInt()}% Lossless · ${report.fidelity.peakSourceSpec}")
      ColophonLine("DEVICES", devSummary)
    }

    Row(
      modifier = Modifier.fillMaxWidth(),
      horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      SwissSecondaryButton(
        label = "+ SAVE TOP PLAYLIST",
        onClick = onCreateTopPlaylist,
        accent = Signal,
        modifier = Modifier.weight(1f),
      )
      SwissSecondaryButton(
        label = "SYNC & LEDGER",
        onClick = onOpenSync,
      )
    }
  }
}

@Composable
private fun WrappedSyncAndLedger(
  report: WrappedReportUi,
  sync: WrappedSyncStatusUi,
  onTriggerSync: (String) -> Unit,
  onToggleAutoSync: () -> Unit,
  onExportJson: () -> Unit,
  onImportJson: () -> Unit,
) {
  var manualAddr by remember { mutableStateOf("") }

  SwissModuleCard("01", "CROSS-DEVICE SYNC · WI-FI & FILE") {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        SwissStampTag(sync.localDeviceName, Ink, Rule)
        SwissStampTag("${sync.totalStoredEvents} SESSIONS", InkDim, Rule)
      }
      sync.lanEndpoint?.let { ep ->
        SwissStampTag("WI-FI ENDPOINT · $ep", Mint, Mint.copy(alpha = 0.5f))
      }

      if (report.devicesMerged.isNotEmpty()) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
          SwissKicker("MERGED DEVICES", color = InkMute)
          report.devicesMerged.forEach { d ->
            Text(
              text = "${d.deviceName} · ${formatDurationEditorial(d.seconds)} (${d.eventCount} sessions)",
              fontFamily = TechnicalMono,
              fontSize = 10.sp,
              color = InkDim,
            )
          }
        }
      }

      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        SwissToggleChip(
          label = if (sync.autoSyncLan) "AUTO WI-FI · ON" else "AUTO WI-FI · OFF",
          selected = sync.autoSyncLan,
          accent = Mint,
          onClick = onToggleAutoSync,
        )
        SwissSecondaryButton(
          label = if (sync.syncInProgress) "SYNCING…" else "SCAN & SYNC",
          onClick = { onTriggerSync("") },
          accent = Signal,
          modifier = Modifier.weight(1f),
        )
      }

      sync.lastSyncMessage?.let { msg ->
        Text(
          text = msg,
          fontFamily = TechnicalMono,
          fontSize = 9.5.sp,
          color = if (msg.contains("FAILED")) Brass else Mint,
        )
      }

      if (sync.discoveredPeers.isNotEmpty()) {
        SwissKicker("PEERS ON WI-FI", color = Mint)
        sync.discoveredPeers.forEach { peer ->
          SwissSubGroup(fillColor = Well, borderColor = Rule) {
            Row(verticalAlignment = Alignment.CenterVertically) {
              Column(modifier = Modifier.weight(1f)) {
                Text(peer.deviceName, fontFamily = CleanSans, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                Text(
                  text = "${peer.platform.uppercase()} · ${peer.addr} · ${peer.eventCount} sessions",
                  fontFamily = TechnicalMono,
                  fontSize = 9.5.sp,
                  color = InkDim,
                )
              }
              SwissSecondaryButton(
                label = "SYNC",
                onClick = { onTriggerSync(peer.addr) },
                accent = Mint,
              )
            }
          }
        }
      }

      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        OutlinedTextField(
          value = manualAddr,
          onValueChange = { manualAddr = it },
          placeholder = { Text("192.168.1.42:45872", fontFamily = TechnicalMono, fontSize = 11.sp, color = InkMute) },
          singleLine = true,
          colors = OutlinedTextFieldDefaults.colors(
            focusedTextColor = Ink,
            unfocusedTextColor = Ink,
            focusedContainerColor = Well,
            unfocusedContainerColor = Well,
            focusedBorderColor = Signal,
            unfocusedBorderColor = Rule,
          ),
          modifier = Modifier.weight(1f),
        )
        SwissSecondaryButton(
          label = "CONNECT",
          onClick = {
            if (manualAddr.isNotBlank()) onTriggerSync(manualAddr.trim())
          },
        )
      }

      Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        SwissSecondaryButton(label = "EXPORT JSON", onClick = onExportJson, modifier = Modifier.weight(1f))
        SwissSecondaryButton(label = "IMPORT JSON", onClick = onImportJson, modifier = Modifier.weight(1f))
      }
    }
  }

  SwissModuleCard("02", "ARCHIVE LEDGER · ${report.periodLabel}") {
    if (report.totalSessions == 0) {
      Text(
        text = "No sessions recorded in this period yet.",
        fontFamily = CleanSans,
        fontSize = 12.5.sp,
        color = InkDim,
      )
    } else {
      Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        SwissKicker("TOP RECORDINGS", color = InkMute)
        report.topTracks.take(10).forEach { tr ->
          Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(String.format("%02d", tr.rank), fontFamily = TechnicalMono, fontSize = 10.sp, color = if (tr.rank == 1) Signal else InkMute)
            Spacer(Modifier.width(8.dp))
            Text(tr.title, fontFamily = CleanSans, fontSize = 12.sp, color = Ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Spacer(Modifier.width(8.dp))
            Text("${tr.playCount}x · ${formatDurationEditorial(tr.seconds)}", fontFamily = TechnicalMono, fontSize = 9.5.sp, color = InkDim)
          }
        }

        if (report.recentSessions.isNotEmpty()) {
          Spacer(Modifier.height(4.dp))
          SwissHairline()
          Spacer(Modifier.height(4.dp))
          SwissKicker("RECENT SESSIONS", color = InkMute)
          report.recentSessions.take(10).forEach { row ->
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
              Text(row.platform, fontFamily = TechnicalMono, fontSize = 9.sp, color = Signal)
              Spacer(Modifier.width(6.dp))
              Text(row.title, fontFamily = CleanSans, fontSize = 11.5.sp, color = Ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
              Spacer(Modifier.width(6.dp))
              Text(formatDurationEditorial(row.durationSecs), fontFamily = TechnicalMono, fontSize = 9.5.sp, color = InkMute)
            }
          }
        }
      }
    }
  }
}

@Composable
private fun StatCell(
  kicker: String,
  value: String,
  sub: String,
  modifier: Modifier = Modifier,
  valueColor: Color = Ink,
) {
  SwissSubGroup(fillColor = Well, borderColor = Rule, modifier = modifier) {
    SwissKicker(kicker, color = InkMute)
    Spacer(Modifier.height(2.dp))
    Text(
      text = value,
      fontFamily = TechnicalMono,
      fontSize = 14.sp,
      fontWeight = FontWeight.Bold,
      color = valueColor,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
    )
    Text(
      text = sub,
      fontFamily = TechnicalMono,
      fontSize = 8.5.sp,
      color = InkDim,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
    )
  }
}

@Composable
private fun ColophonLine(label: String, value: String) {
  Row(
    modifier = Modifier
      .fillMaxWidth()
      .padding(vertical = 2.dp),
  ) {
    Text(
      text = label,
      fontFamily = TechnicalMono,
      fontSize = 9.5.sp,
      color = InkMute,
      modifier = Modifier.width(86.dp),
    )
    Text(
      text = value,
      fontFamily = TechnicalMono,
      fontSize = 10.sp,
      fontWeight = FontWeight.SemiBold,
      color = Ink,
      maxLines = 2,
      overflow = TextOverflow.Ellipsis,
      modifier = Modifier.weight(1f),
    )
  }
}

private fun Modifier.drawCornerTicks(color: Color): Modifier = this.drawBehind {
  val inset = 14f
  val len = 14f
  val l = inset
  val t = inset
  val r = size.width - inset
  val b = size.height - inset
  if (r > l + len * 2 && b > t + len * 2) {
    drawLine(color, Offset(l, t), Offset(l + len, t), strokeWidth = 1.5f)
    drawLine(color, Offset(l, t), Offset(l, t + len), strokeWidth = 1.5f)
    drawLine(color, Offset(r, t), Offset(r - len, t), strokeWidth = 1.5f)
    drawLine(color, Offset(r, t), Offset(r, t + len), strokeWidth = 1.5f)
    drawLine(color, Offset(l, b), Offset(l + len, b), strokeWidth = 1.5f)
    drawLine(color, Offset(l, b), Offset(l, b - len), strokeWidth = 1.5f)
    drawLine(color, Offset(r, b), Offset(r - len, b), strokeWidth = 1.5f)
    drawLine(color, Offset(r, b), Offset(r, b - len), strokeWidth = 1.5f)
  }
}
