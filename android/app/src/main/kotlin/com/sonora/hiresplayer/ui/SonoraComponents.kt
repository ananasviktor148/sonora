package com.sonora.hiresplayer.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.sonora.hiresplayer.ui.theme.*
import kotlin.math.log10

@Composable
fun SwissHairline(color: Color = Rule, modifier: Modifier = Modifier) {
  Box(
    modifier = modifier
      .fillMaxWidth()
      .height(1.dp)
      .background(color),
  )
}

@Composable
fun SwissKicker(text: String, color: Color = InkMute, modifier: Modifier = Modifier) {
  Text(
    text = text.uppercase(),
    fontFamily = TechnicalMono,
    fontSize = 10.sp,
    fontWeight = FontWeight.Bold,
    letterSpacing = 0.8.sp,
    color = color,
    modifier = modifier,
  )
}

@Composable
fun SwissModuleCard(
  index: String,
  title: String,
  modifier: Modifier = Modifier,
  headerAction: (@Composable () -> Unit)? = null,
  content: @Composable ColumnScope.() -> Unit,
) {
  Column(
    modifier = modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(6.dp))
      .background(Surface)
      .border(1.dp, Rule, RoundedCornerShape(6.dp))
      .padding(16.dp),
  ) {
    Row(
      modifier = Modifier.fillMaxWidth(),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(
        text = index,
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        color = Signal,
      )
      Spacer(Modifier.width(8.dp))
      Text(
        text = title.uppercase(),
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 0.6.sp,
        color = InkDim,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.weight(1f),
      )
      headerAction?.invoke()
    }
    Spacer(Modifier.height(10.dp))
    SwissHairline()
    Spacer(Modifier.height(12.dp))
    content()
  }
}

@Composable
fun SwissSubGroup(
  modifier: Modifier = Modifier,
  borderColor: Color = Rule,
  fillColor: Color = SurfaceAlt,
  content: @Composable ColumnScope.() -> Unit,
) {
  Column(
    modifier = modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(5.dp))
      .background(fillColor)
      .border(1.dp, borderColor, RoundedCornerShape(5.dp))
      .padding(12.dp),
    content = content,
  )
}

@Composable
fun SwissPrimaryButton(
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  fillColor: Color = Signal,
  textColor: Color = Ground,
) {
  Surface(
    onClick = onClick,
    shape = RoundedCornerShape(4.dp),
    color = fillColor,
    border = BorderStroke(1.dp, fillColor),
    modifier = modifier.heightIn(min = 34.dp),
  ) {
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
    ) {
      Text(
        text = label,
        fontFamily = TechnicalMono,
        fontSize = 11.sp,
        fontWeight = FontWeight.Bold,
        color = textColor,
        maxLines = 1,
      )
    }
  }
}

@Composable
fun SwissSecondaryButton(
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  accent: Color? = null,
) {
  Surface(
    onClick = onClick,
    shape = RoundedCornerShape(4.dp),
    color = SurfaceAlt,
    border = BorderStroke(1.dp, accent ?: RuleStrong),
    modifier = modifier.heightIn(min = 34.dp),
  ) {
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier.padding(horizontal = 11.dp, vertical = 7.dp),
    ) {
      Text(
        text = label,
        fontFamily = TechnicalMono,
        fontSize = 10.5.sp,
        fontWeight = FontWeight.SemiBold,
        color = accent ?: Ink,
        maxLines = 1,
      )
    }
  }
}

@Composable
fun SwissGhostButton(
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  accent: Color? = null,
) {
  Surface(
    onClick = onClick,
    shape = RoundedCornerShape(4.dp),
    color = Color.Transparent,
    border = BorderStroke(1.dp, accent ?: Rule),
    modifier = modifier.heightIn(min = 30.dp),
  ) {
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier.padding(horizontal = 9.dp, vertical = 5.dp),
    ) {
      Text(
        text = label,
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        fontWeight = FontWeight.SemiBold,
        color = accent ?: InkDim,
        maxLines = 1,
      )
    }
  }
}

@Composable
fun SwissToggleChip(
  label: String,
  selected: Boolean,
  accent: Color,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
) {
  Surface(
    onClick = onClick,
    shape = RoundedCornerShape(4.dp),
    color = if (selected) SurfaceAlt else Ground,
    border = BorderStroke(1.dp, if (selected) accent else Rule),
    modifier = modifier.heightIn(min = 32.dp),
  ) {
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
    ) {
      Text(
        text = label,
        fontFamily = TechnicalMono,
        fontSize = 10.sp,
        fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
        color = if (selected) accent else InkDim,
        maxLines = 1,
      )
    }
  }
}

@Composable
fun SwissStampTag(text: String, textColor: Color, borderColor: Color) {
  Box(
    modifier = Modifier
      .clip(RoundedCornerShape(3.dp))
      .background(Ground)
      .border(1.dp, borderColor, RoundedCornerShape(3.dp))
      .padding(horizontal = 7.dp, vertical = 3.dp),
  ) {
    Text(
      text = text.uppercase(),
      fontFamily = TechnicalMono,
      fontSize = 9.sp,
      fontWeight = FontWeight.Bold,
      color = textColor,
    )
  }
}

@Composable
fun SwissSlider(
  value: Float,
  onValueChange: (Float) -> Unit,
  valueRange: ClosedFloatingPointRange<Float>,
  modifier: Modifier = Modifier,
  accent: Color = Signal,
  onValueChangeFinished: (() -> Unit)? = null,
) {
  Slider(
    value = value.coerceIn(valueRange.start, valueRange.endInclusive),
    onValueChange = onValueChange,
    onValueChangeFinished = onValueChangeFinished,
    valueRange = valueRange,
    colors = SliderDefaults.colors(
      thumbColor = Ink,
      activeTrackColor = accent,
      inactiveTrackColor = Rule,
    ),
    modifier = modifier,
  )
}

@Composable
fun SwissScrubBar(
  position: Double,
  duration: Double,
  onSeek: (Double) -> Unit,
  modifier: Modifier = Modifier,
) {
  var draggingFrac by remember { mutableStateOf<Float?>(null) }
  val liveFrac = if (duration > 0.0) (position / duration).toFloat().coerceIn(0f, 1f) else 0f
  val shownFrac = draggingFrac ?: liveFrac

  Box(
    modifier = modifier
      .fillMaxWidth()
      .height(28.dp)
      .pointerInput(duration) {
        detectTapGestures { offset ->
          if (duration > 0.0 && size.width > 0) {
            val f = (offset.x / size.width).coerceIn(0f, 1f)
            onSeek(f.toDouble() * duration)
          }
        }
      }
      .pointerInput(duration) {
        detectHorizontalDragGestures(
          onDragStart = { offset ->
            if (duration > 0.0 && size.width > 0) {
              draggingFrac = (offset.x / size.width).coerceIn(0f, 1f)
            }
          },
          onHorizontalDrag = { change, _ ->
            if (duration > 0.0 && size.width > 0) {
              draggingFrac = (change.position.x / size.width).coerceIn(0f, 1f)
            }
          },
          onDragEnd = {
            draggingFrac?.let { f ->
              if (duration > 0.0) onSeek(f.toDouble() * duration)
            }
            draggingFrac = null
          },
          onDragCancel = { draggingFrac = null },
        )
      },
  ) {
    Canvas(modifier = Modifier.fillMaxSize()) {
      val cy = size.height / 2f
      drawLine(Rule, Offset(0f, cy), Offset(size.width, cy), strokeWidth = 3.dp.toPx())
      val headX = size.width * shownFrac
      if (shownFrac > 0f) {
        drawLine(Signal, Offset(0f, cy), Offset(headX, cy), strokeWidth = 3.dp.toPx())
      }
      drawRoundRect(
        color = Ink,
        topLeft = Offset((headX - 3.dp.toPx()).coerceIn(0f, size.width - 6.dp.toPx()), cy - 8.dp.toPx()),
        size = Size(6.dp.toPx(), 16.dp.toPx()),
        cornerRadius = CornerRadius(2.dp.toPx()),
      )
    }
  }
}

@Composable
fun AtelierPlayDialButton(
  isPlaying: Boolean,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
) {
  Surface(
    onClick = onClick,
    shape = androidx.compose.foundation.shape.CircleShape,
    color = Signal,
    border = BorderStroke(1.dp, Signal),
    modifier = modifier.size(52.dp),
  ) {
    Box(contentAlignment = Alignment.Center, modifier = Modifier.fillMaxSize()) {
      Canvas(modifier = Modifier.size(20.dp)) {
        val glyphColor = Color(0xFFFDFCF9)
        if (isPlaying) {
          val bw = size.width * 0.24f
          val bh = size.height * 0.72f
          val top = (size.height - bh) * 0.5f
          drawRoundRect(
            color = glyphColor,
            topLeft = Offset(size.width * 0.20f, top),
            size = Size(bw, bh),
            cornerRadius = CornerRadius(2f, 2f),
          )
          drawRoundRect(
            color = glyphColor,
            topLeft = Offset(size.width * 0.56f, top),
            size = Size(bw, bh),
            cornerRadius = CornerRadius(2f, 2f),
          )
        } else {
          val path = Path().apply {
            moveTo(size.width * 0.26f, size.height * 0.14f)
            lineTo(size.width * 0.84f, size.height * 0.50f)
            lineTo(size.width * 0.26f, size.height * 0.86f)
            close()
          }
          drawPath(path, color = glyphColor)
        }
      }
    }
  }
}

@Composable
fun AtelierTransportChip(
  label: String,
  onClick: () -> Unit,
  activeAccent: Color? = null,
  modifier: Modifier = Modifier,
) {
  val isActive = activeAccent != null
  Surface(
    onClick = onClick,
    shape = RoundedCornerShape(8.dp),
    color = if (isActive) SurfaceAlt else Ground,
    border = BorderStroke(1.dp, activeAccent ?: Rule),
    modifier = modifier.height(40.dp),
  ) {
    Column(
      horizontalAlignment = Alignment.CenterHorizontally,
      verticalArrangement = Arrangement.Center,
      modifier = Modifier.padding(horizontal = 10.dp),
    ) {
      Text(
        text = label,
        fontFamily = TechnicalMono,
        fontSize = 11.sp,
        fontWeight = if (isActive) FontWeight.Bold else FontWeight.SemiBold,
        color = activeAccent ?: InkDim,
        maxLines = 1,
      )
      if (isActive) {
        Spacer(Modifier.height(2.dp))
        Box(
          modifier = Modifier
            .size(4.dp)
            .clip(androidx.compose.foundation.shape.CircleShape)
            .background(activeAccent!!),
        )
      }
    }
  }
}

@Composable
fun SpectrumAnalyzerCanvas(
  visualizer: FloatArray,
  modifier: Modifier = Modifier,
) {
  Column(
    modifier = modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(6.dp))
      .background(Well)
      .border(1.dp, Rule, RoundedCornerShape(6.dp))
      .padding(horizontal = 12.dp, vertical = 10.dp),
  ) {
    Canvas(
      modifier = Modifier
        .fillMaxWidth()
        .height(126.dp),
    ) {
      val bands = 48
      val padTop = 6.dp.toPx()
      val padBot = 4.dp.toPx()
      val plotH = (size.height - padTop - padBot).coerceAtLeast(12f)
      val baseY = padTop + plotH

      // Calibrated 0 / -20 / -40 / -60 dB hairline grid
      for (i in 0..3) {
        val y = padTop + plotH * (i / 3f)
        drawLine(Rule.copy(alpha = 0.55f), Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
      }

      val stepX = size.width / (bands - 1).coerceAtLeast(1)
      val pts = Array(bands) { i ->
        val v = visualizer.getOrElse(i) { 0f }.coerceIn(0f, 1f)
        Offset(i * stepX, baseY - v * plotH)
      }

      // Smooth Atelier R1 Ink Curve + translucent fill
      val linePath = Path().apply {
        moveTo(pts[0].x, pts[0].y)
        for (i in 1 until bands) {
          val prev = pts[i - 1]
          val cur = pts[i]
          val midX = (prev.x + cur.x) * 0.5f
          cubicTo(midX, prev.y, midX, cur.y, cur.x, cur.y)
        }
      }
      val fillPath = Path().apply {
        addPath(linePath)
        lineTo(size.width, baseY)
        lineTo(0f, baseY)
        close()
      }

      drawPath(
        path = fillPath,
        brush = Brush.verticalGradient(
          colors = listOf(
            Signal.copy(alpha = if (atelierDarkMode) 0.30f else 0.22f),
            Ink.copy(alpha = if (atelierDarkMode) 0.04f else 0.05f),
          ),
          startY = padTop,
          endY = baseY,
        ),
      )

      drawPath(
        path = linePath,
        color = Ink,
        style = Stroke(width = 2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
      )

      // Crisp vermilion peak-hold markers
      val markerHalf = (stepX * 0.28f).coerceIn(1.5f, 4.dp.toPx())
      for (i in 0 until bands) {
        val pk = visualizer.getOrElse(bands + i) { 0f }.coerceIn(0f, 1f)
        if (pk > 0.03f) {
          val py = baseY - pk * plotH
          val cx = pts[i].x
          drawLine(
            color = Signal,
            start = Offset((cx - markerHalf).coerceAtLeast(0f), py),
            end = Offset((cx + markerHalf).coerceAtMost(size.width), py),
            strokeWidth = 1.6.dp.toPx(),
            cap = StrokeCap.Round,
          )
        }
      }
    }
    Spacer(Modifier.height(6.dp))
    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
      listOf("24HZ", "100HZ", "500HZ", "2KHZ", "8KHZ", "20KHZ").forEach { lbl ->
        Text(lbl, fontFamily = TechnicalMono, fontSize = 8.5.sp, color = InkMute)
      }
    }
  }
}

@Composable
fun ChannelMeterBar(
  label: String,
  peak: Float,
  rms: Float,
  hold: Float,
  modifier: Modifier = Modifier,
) {
  val pk = peak.coerceIn(0f, 1f)
  val r = rms.coerceIn(0f, 1f)
  val h = hold.coerceIn(0f, 1f)
  val dbStr = if (pk > 0.0002f) String.format("%+5.1f", 20f * log10(pk)) else "  -∞ "

  Row(
    modifier = modifier.fillMaxWidth(),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Text(
      text = label,
      fontFamily = TechnicalMono,
      fontSize = 10.sp,
      fontWeight = FontWeight.Bold,
      color = InkDim,
      modifier = Modifier.width(34.dp),
    )
    Canvas(
      modifier = Modifier
        .weight(1f)
        .height(10.dp)
        .clip(RoundedCornerShape(2.dp))
        .background(Well)
        .border(1.dp, Rule, RoundedCornerShape(2.dp)),
    ) {
      if (pk > 0.001f) {
        val col = if (pk > 0.92f) Alert else if (pk > 0.72f) Signal else RuleStrong
        drawRect(col, Offset.Zero, Size(size.width * pk, size.height))
      }
      if (r > 0.001f) {
        drawRect(Mint, Offset.Zero, Size(size.width * r, size.height))
      }
      if (h > 0.02f) {
        val hx = size.width * h
        drawLine(Ink, Offset(hx, 0f), Offset(hx, size.height), strokeWidth = 1.5.dp.toPx())
      }
    }
    Spacer(Modifier.width(8.dp))
    Text(
      text = dbStr,
      fontFamily = TechnicalMono,
      fontSize = 9.5.sp,
      color = if (pk > 0.92f) Alert else InkMute,
      modifier = Modifier.width(42.dp),
    )
  }
}

@Composable
fun MiniChannelClickableRow(
  label: String,
  peak: Float,
  rms: Float,
  hold: Float,
  muted: Boolean,
  solo: Boolean,
  onToggleMute: () -> Unit,
  onToggleSolo: () -> Unit,
) {
  Row(
    modifier = Modifier
      .fillMaxWidth()
      .padding(vertical = 3.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    ChannelMeterBar(
      label = label,
      peak = peak,
      rms = rms,
      hold = hold,
      modifier = Modifier.weight(1f),
    )
    Spacer(Modifier.width(8.dp))
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier
        .size(28.dp)
        .clip(RoundedCornerShape(4.dp))
        .background(if (muted) Alert.copy(alpha = 0.2f) else SurfaceAlt)
        .border(1.dp, if (muted) Alert else Rule, RoundedCornerShape(4.dp))
        .clickable { onToggleMute() },
    ) {
      Text("M", fontFamily = TechnicalMono, fontSize = 10.sp, fontWeight = FontWeight.Bold, color = if (muted) Alert else InkDim)
    }
    Spacer(Modifier.width(6.dp))
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier
        .size(28.dp)
        .clip(RoundedCornerShape(4.dp))
        .background(if (solo) Brass.copy(alpha = 0.2f) else SurfaceAlt)
        .border(1.dp, if (solo) Brass else Rule, RoundedCornerShape(4.dp))
        .clickable { onToggleSolo() },
    ) {
      Text("S", fontFamily = TechnicalMono, fontSize = 10.sp, fontWeight = FontWeight.Bold, color = if (solo) Brass else InkDim)
    }
  }
}
