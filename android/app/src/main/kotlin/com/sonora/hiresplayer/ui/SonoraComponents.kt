package com.sonora.hiresplayer.ui

import android.provider.Settings
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.sonora.hiresplayer.ui.theme.*
import kotlin.math.log10

// ── Crisp Atelier R1 Vector Icon Set (24×24 viewport, uniform 2f outline stroke) ──

private fun sonoraVector(
  name: String,
  autoMirror: Boolean = false,
  block: ImageVector.Builder.() -> Unit,
): ImageVector = ImageVector.Builder(
  name = name,
  defaultWidth = 24.dp,
  defaultHeight = 24.dp,
  viewportWidth = 24f,
  viewportHeight = 24f,
  autoMirror = autoMirror,
).apply(block).build()

val SonoraIconPrev: ImageVector by lazy {
  sonoraVector("SonoraPrev") {
    path(fill = SolidColor(Color.Black)) {
      moveTo(5f, 5f)
      lineTo(7.5f, 5f)
      lineTo(7.5f, 19f)
      lineTo(5f, 19f)
      close()
      moveTo(9.5f, 12f)
      lineTo(19f, 5.5f)
      lineTo(19f, 18.5f)
      close()
    }
  }
}

val SonoraIconNext: ImageVector by lazy {
  sonoraVector("SonoraNext") {
    path(fill = SolidColor(Color.Black)) {
      moveTo(5f, 5.5f)
      lineTo(14.5f, 12f)
      lineTo(5f, 18.5f)
      close()
      moveTo(16.5f, 5f)
      lineTo(19f, 5f)
      lineTo(19f, 19f)
      lineTo(16.5f, 19f)
      close()
    }
  }
}

val SonoraIconPlay: ImageVector by lazy {
  sonoraVector("SonoraPlay", autoMirror = false) {
    path(fill = SolidColor(Color.Black)) {
      // Shifted right so triangle centroid (12.17, 12.0) aligns optically in 24×24 viewport
      moveTo(8f, 4.5f)
      lineTo(20.5f, 12f)
      lineTo(8f, 19.5f)
      close()
    }
  }
}

val SonoraIconPause: ImageVector by lazy {
  sonoraVector("SonoraPause") {
    path(fill = SolidColor(Color.Black)) {
      moveTo(6f, 5f)
      lineTo(10f, 5f)
      lineTo(10f, 19f)
      lineTo(6f, 19f)
      close()
      moveTo(14f, 5f)
      lineTo(18f, 5f)
      lineTo(18f, 19f)
      lineTo(14f, 19f)
      close()
    }
  }
}

val SonoraIconStop: ImageVector by lazy {
  sonoraVector("SonoraStop") {
    path(fill = SolidColor(Color.Black)) {
      moveTo(6f, 6f)
      lineTo(18f, 6f)
      lineTo(18f, 18f)
      lineTo(6f, 18f)
      close()
    }
  }
}

val SonoraIconMore: ImageVector by lazy {
  sonoraVector("SonoraMore") {
    path(fill = SolidColor(Color.Black)) {
      // Three clean circular dots at x = 5, 12, 19
      moveTo(5f, 10.2f)
      arcTo(1.8f, 1.8f, 0f, true, true, 5f, 13.8f)
      arcTo(1.8f, 1.8f, 0f, true, true, 5f, 10.2f)
      close()
      moveTo(12f, 10.2f)
      arcTo(1.8f, 1.8f, 0f, true, true, 12f, 13.8f)
      arcTo(1.8f, 1.8f, 0f, true, true, 12f, 10.2f)
      close()
      moveTo(19f, 10.2f)
      arcTo(1.8f, 1.8f, 0f, true, true, 19f, 13.8f)
      arcTo(1.8f, 1.8f, 0f, true, true, 19f, 10.2f)
      close()
    }
  }
}

val SonoraIconClose: ImageVector by lazy {
  sonoraVector("SonoraClose") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
    ) {
      moveTo(6f, 6f)
      lineTo(18f, 18f)
      moveTo(18f, 6f)
      lineTo(6f, 18f)
    }
  }
}

val SonoraIconHelp: ImageVector by lazy {
  sonoraVector("SonoraHelp") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
      strokeLineJoin = StrokeJoin.Round,
    ) {
      moveTo(12f, 3f)
      arcTo(9f, 9f, 0f, true, true, 11.99f, 3f)
      close()
      moveTo(9.4f, 9.3f)
      curveTo(9.4f, 7.8f, 10.6f, 6.8f, 12.1f, 6.8f)
      curveTo(13.6f, 6.8f, 14.7f, 7.8f, 14.7f, 9.1f)
      curveTo(14.7f, 10.3f, 13.7f, 11.0f, 12.6f, 11.6f)
      curveTo(12.2f, 11.9f, 12.0f, 12.3f, 12.0f, 13.1f)
    }
    path(fill = SolidColor(Color.Black)) {
      moveTo(12f, 15.8f)
      arcTo(1.2f, 1.2f, 0f, true, true, 12f, 18.2f)
      arcTo(1.2f, 1.2f, 0f, true, true, 12f, 15.8f)
      close()
    }
  }
}

val SonoraIconTheme: ImageVector by lazy {
  sonoraVector("SonoraTheme") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
    ) {
      moveTo(12f, 3.5f)
      arcTo(8.5f, 8.5f, 0f, true, true, 11.99f, 3.5f)
      close()
    }
    path(fill = SolidColor(Color.Black)) {
      moveTo(12f, 3.5f)
      arcTo(8.5f, 8.5f, 0f, false, true, 12f, 20.5f)
      close()
    }
  }
}

val SonoraIconQueue: ImageVector by lazy {
  sonoraVector("SonoraQueue", autoMirror = true) {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
    ) {
      moveTo(4f, 6.5f)
      lineTo(20f, 6.5f)
      moveTo(4f, 12f)
      lineTo(14f, 12f)
      moveTo(4f, 17.5f)
      lineTo(12f, 17.5f)
    }
    path(fill = SolidColor(Color.Black)) {
      moveTo(16f, 12.5f)
      lineTo(21f, 15.5f)
      lineTo(16f, 18.5f)
      close()
    }
  }
}

val SonoraIconTune: ImageVector by lazy {
  sonoraVector("SonoraTune") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
    ) {
      moveTo(4f, 6.5f)
      lineTo(20f, 6.5f)
      moveTo(4f, 12f)
      lineTo(20f, 12f)
      moveTo(4f, 17.5f)
      lineTo(20f, 17.5f)
    }
    path(fill = SolidColor(Color.Black)) {
      moveTo(9f, 4.3f)
      arcTo(2.2f, 2.2f, 0f, true, true, 9f, 8.7f)
      arcTo(2.2f, 2.2f, 0f, true, true, 9f, 4.3f)
      close()
      moveTo(15.5f, 9.8f)
      arcTo(2.2f, 2.2f, 0f, true, true, 15.5f, 14.2f)
      arcTo(2.2f, 2.2f, 0f, true, true, 15.5f, 9.8f)
      close()
      moveTo(10.5f, 15.3f)
      arcTo(2.2f, 2.2f, 0f, true, true, 10.5f, 19.7f)
      arcTo(2.2f, 2.2f, 0f, true, true, 10.5f, 15.3f)
      close()
    }
  }
}

val SonoraIconEqualizer: ImageVector by lazy {
  sonoraVector("SonoraEqualizer") {
    path(fill = SolidColor(Color.Black)) {
      moveTo(4.5f, 11f)
      lineTo(7.5f, 11f)
      lineTo(7.5f, 19.5f)
      lineTo(4.5f, 19.5f)
      close()
      moveTo(10.5f, 4.5f)
      lineTo(13.5f, 4.5f)
      lineTo(13.5f, 19.5f)
      lineTo(10.5f, 19.5f)
      close()
      moveTo(16.5f, 8.5f)
      lineTo(19.5f, 8.5f)
      lineTo(19.5f, 19.5f)
      lineTo(16.5f, 19.5f)
      close()
    }
  }
}

val SonoraIconLyrics: ImageVector by lazy {
  sonoraVector("SonoraLyrics", autoMirror = true) {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
      strokeLineJoin = StrokeJoin.Round,
    ) {
      moveTo(5f, 4f)
      lineTo(19f, 4f)
      lineTo(19f, 16.5f)
      lineTo(11f, 16.5f)
      lineTo(7f, 20f)
      lineTo(7f, 16.5f)
      lineTo(5f, 16.5f)
      close()
      moveTo(8.5f, 8.5f)
      lineTo(15.5f, 8.5f)
      moveTo(8.5f, 12.2f)
      lineTo(13.5f, 12.2f)
    }
  }
}

val SonoraIconPlaying: ImageVector by lazy {
  sonoraVector("SonoraPlaying") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
    ) {
      moveTo(12f, 3.5f)
      arcTo(8.5f, 8.5f, 0f, true, true, 11.99f, 3.5f)
      close()
    }
    path(fill = SolidColor(Color.Black)) {
      moveTo(12f, 9.5f)
      arcTo(2.5f, 2.5f, 0f, true, true, 12f, 14.5f)
      arcTo(2.5f, 2.5f, 0f, true, true, 12f, 9.5f)
      close()
    }
  }
}

val SonoraIconAdd: ImageVector by lazy {
  sonoraVector("SonoraAdd") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
    ) {
      moveTo(12f, 5f)
      lineTo(12f, 19f)
      moveTo(5f, 12f)
      lineTo(19f, 12f)
    }
  }
}

val SonoraIconArrowUp: ImageVector by lazy {
  sonoraVector("SonoraArrowUp") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
      strokeLineJoin = StrokeJoin.Round,
    ) {
      moveTo(6f, 14.5f)
      lineTo(12f, 8.5f)
      lineTo(18f, 14.5f)
    }
  }
}

val SonoraIconArrowDown: ImageVector by lazy {
  sonoraVector("SonoraArrowDown") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
      strokeLineJoin = StrokeJoin.Round,
    ) {
      moveTo(6f, 9.5f)
      lineTo(12f, 15.5f)
      lineTo(18f, 9.5f)
    }
  }
}

val SonoraIconChevronRight: ImageVector by lazy {
  sonoraVector("SonoraChevronRight", autoMirror = true) {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
      strokeLineJoin = StrokeJoin.Round,
    ) {
      moveTo(9.5f, 6f)
      lineTo(15.5f, 12f)
      lineTo(9.5f, 18f)
    }
  }
}

val SonoraIconRefresh: ImageVector by lazy {
  sonoraVector("SonoraRefresh") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
      strokeLineJoin = StrokeJoin.Round,
    ) {
      moveTo(18.5f, 8f)
      arcTo(7.2f, 7.2f, 0f, true, false, 19.2f, 13.5f)
      moveTo(19f, 4.5f)
      lineTo(19f, 8.5f)
      lineTo(15f, 8.5f)
    }
  }
}

val SonoraIconReorder: ImageVector by lazy {
  sonoraVector("SonoraReorder") {
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
    ) {
      moveTo(5f, 8f)
      lineTo(19f, 8f)
      moveTo(5f, 12f)
      lineTo(19f, 12f)
      moveTo(5f, 16f)
      lineTo(19f, 16f)
    }
  }
}

val SonoraIconVolume: ImageVector by lazy {
  sonoraVector("SonoraVolume") {
    path(fill = SolidColor(Color.Black)) {
      moveTo(4f, 9.5f)
      lineTo(8.5f, 9.5f)
      lineTo(13.5f, 5.5f)
      lineTo(13.5f, 18.5f)
      lineTo(8.5f, 14.5f)
      lineTo(4f, 14.5f)
      close()
    }
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
    ) {
      moveTo(16.5f, 9f)
      curveTo(17.8f, 10.4f, 17.8f, 13.6f, 16.5f, 15f)
      moveTo(19f, 6.8f)
      curveTo(21.2f, 9.6f, 21.2f, 14.4f, 19f, 17.2f)
    }
  }
}

val SonoraIconVolumeMute: ImageVector by lazy {
  sonoraVector("SonoraVolumeMute") {
    path(fill = SolidColor(Color.Black)) {
      moveTo(4f, 9.5f)
      lineTo(8.5f, 9.5f)
      lineTo(13.5f, 5.5f)
      lineTo(13.5f, 18.5f)
      lineTo(8.5f, 14.5f)
      lineTo(4f, 14.5f)
      close()
    }
    path(
      stroke = SolidColor(Color.Black),
      strokeLineWidth = 2.0f,
      strokeLineCap = StrokeCap.Round,
    ) {
      moveTo(16.2f, 9.2f)
      lineTo(20.8f, 14.8f)
      moveTo(20.8f, 9.2f)
      lineTo(16.2f, 14.8f)
    }
  }
}

// ── Tactile Motion & Reduced-Motion Helpers ──────────────────────────────────

@Composable
fun rememberReducedMotion(): Boolean {
  val context = LocalContext.current
  return remember(context) {
    try {
      Settings.Global.getFloat(
        context.contentResolver,
        Settings.Global.ANIMATOR_DURATION_SCALE,
        1f,
      ) == 0f
    } catch (_: Exception) {
      false
    }
  }
}

@Composable
fun Modifier.atelierPressScale(
  enabled: Boolean = true,
  interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
): Modifier {
  val reducedMotion = rememberReducedMotion()
  val pressed by interactionSource.collectIsPressedAsState()
  val scale by animateFloatAsState(
    targetValue = if (enabled && !reducedMotion && pressed) 0.96f else 1f,
    animationSpec = tween(
      durationMillis = if (reducedMotion) 0 else 140,
      easing = FastOutSlowInEasing,
    ),
    label = "atelierPressScale",
  )
  return this.graphicsLayer {
    scaleX = scale
    scaleY = scale
  }
}

// ── Atelier R1 Core Components ───────────────────────────────────────────────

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
    style = MaterialTheme.typography.labelSmall,
    fontWeight = FontWeight.Bold,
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
      .clip(RoundedCornerShape(16.dp))
      .background(Surface)
      .border(1.dp, Rule, RoundedCornerShape(16.dp))
      .padding(20.dp),
  ) {
    Row(
      modifier = Modifier.fillMaxWidth(),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(
        text = index,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.Bold,
        color = Signal,
      )
      Spacer(Modifier.width(8.dp))
      Text(
        text = title.uppercase(),
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.Bold,
        color = InkDim,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.weight(1f),
      )
      headerAction?.invoke()
    }
    Spacer(Modifier.height(12.dp))
    SwissHairline()
    Spacer(Modifier.height(16.dp))
    content()
  }
}

@Composable
fun SwissSubGroup(
  modifier: Modifier = Modifier,
  borderColor: Color = Color.Transparent,
  fillColor: Color = Ground,
  content: @Composable ColumnScope.() -> Unit,
) {
  Column(
    modifier = modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(12.dp))
      .background(fillColor)
      .then(
        if (borderColor != Color.Transparent) {
          Modifier.border(1.dp, borderColor, RoundedCornerShape(12.dp))
        } else {
          Modifier
        },
      )
      .padding(16.dp),
    content = content,
  )
}

@Composable
fun SwissPrimaryButton(
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  fillColor: Color = Signal,
  textColor: Color = OnSignal,
) {
  val interactionSource = remember { MutableInteractionSource() }
  val shape = RoundedCornerShape(10.dp)
  Box(
    contentAlignment = Alignment.Center,
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .clickable(
        interactionSource = interactionSource,
        indication = null,
        role = Role.Button,
        onClick = onClick,
      )
      .padding(vertical = 3.dp)
      .clip(shape)
      .background(fillColor)
      .border(1.dp, fillColor, shape)
      .padding(horizontal = 16.dp, vertical = 10.dp),
  ) {
    Text(
      text = label,
      style = MaterialTheme.typography.labelLarge,
      color = textColor,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
    )
  }
}

@Composable
fun SwissSecondaryButton(
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  accent: Color? = null,
) {
  val interactionSource = remember { MutableInteractionSource() }
  val shape = RoundedCornerShape(10.dp)
  Box(
    contentAlignment = Alignment.Center,
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .clickable(
        interactionSource = interactionSource,
        indication = null,
        role = Role.Button,
        onClick = onClick,
      )
      .padding(vertical = 3.dp)
      .clip(shape)
      .background(SurfaceAlt)
      .border(1.dp, accent ?: RuleStrong, shape)
      .padding(horizontal = 16.dp, vertical = 10.dp),
  ) {
    Text(
      text = label,
      style = MaterialTheme.typography.labelMedium,
      fontWeight = FontWeight.SemiBold,
      color = accent ?: Ink,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
    )
  }
}

@Composable
fun SwissGhostButton(
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  accent: Color? = null,
) {
  val interactionSource = remember { MutableInteractionSource() }
  val shape = RoundedCornerShape(10.dp)
  Box(
    contentAlignment = Alignment.Center,
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .clickable(
        interactionSource = interactionSource,
        indication = null,
        role = Role.Button,
        onClick = onClick,
      )
      .padding(vertical = 4.dp)
      .clip(shape)
      .border(1.dp, accent ?: Rule, shape)
      .padding(horizontal = 14.dp, vertical = 8.dp),
  ) {
    Text(
      text = label,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.SemiBold,
      color = accent ?: InkDim,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
    )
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
  val interactionSource = remember { MutableInteractionSource() }
  val shape = RoundedCornerShape(10.dp)
  Box(
    contentAlignment = Alignment.Center,
    modifier = modifier
      .heightIn(min = 48.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .clickable(
        interactionSource = interactionSource,
        indication = null,
        role = Role.Button,
        onClick = onClick,
      )
      .semantics {
        this.selected = selected
      }
      .padding(vertical = 4.dp)
      .clip(shape)
      .background(if (selected) SurfaceAlt else Ground)
      .border(1.dp, if (selected) accent else Rule, shape)
      .padding(horizontal = 14.dp, vertical = 8.dp),
  ) {
    Text(
      text = label,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
      color = if (selected) accent else InkDim,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
    )
  }
}

@Composable
fun SwissStampTag(
  text: String,
  textColor: Color,
  borderColor: Color,
  modifier: Modifier = Modifier,
) {
  Box(
    modifier = modifier
      .clip(RoundedCornerShape(4.dp))
      .background(Ground)
      .border(1.dp, borderColor, RoundedCornerShape(4.dp))
      .padding(horizontal = 8.dp, vertical = 4.dp),
  ) {
    Text(
      text = text.uppercase(),
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.Bold,
      color = textColor,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
    )
  }
}

@Composable
fun AtelierIconButton(
  icon: ImageVector,
  contentDescription: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  tint: Color = Ink,
  containerColor: Color = Color.Transparent,
  borderColor: Color? = Rule,
  iconSize: Int = 20,
  enabled: Boolean = true,
) {
  val effectiveTint = if (enabled) tint else InkMute.copy(alpha = 0.45f)
  val effectiveBorder = borderColor?.let {
    BorderStroke(1.dp, if (enabled) it else Rule.copy(alpha = 0.5f))
  }
  Surface(
    onClick = onClick,
    enabled = enabled,
    shape = RoundedCornerShape(8.dp),
    color = if (enabled) containerColor else Color.Transparent,
    border = effectiveBorder,
    modifier = modifier
      .sizeIn(minWidth = 48.dp, minHeight = 48.dp)
      .semantics {
        this.contentDescription = contentDescription
        role = Role.Button
      },
  ) {
    Box(contentAlignment = Alignment.Center, modifier = Modifier.padding(12.dp)) {
      Icon(
        imageVector = icon,
        contentDescription = null,
        tint = effectiveTint,
        modifier = Modifier.size(iconSize.dp),
      )
    }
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
  contentDescription: String? = null,
) {
  // Buffer active drag locally so 180 ms engine snapshot polling never rubber-bands the thumb
  var localDrag by remember { mutableStateOf<Float?>(null) }
  val shown = (localDrag ?: value).coerceIn(valueRange.start, valueRange.endInclusive)

  Slider(
    value = shown,
    onValueChange = { v ->
      localDrag = v
      onValueChange(v)
    },
    onValueChangeFinished = {
      localDrag = null
      onValueChangeFinished?.invoke()
    },
    valueRange = valueRange,
    colors = SliderDefaults.colors(
      thumbColor = Ink,
      activeTrackColor = accent,
      inactiveTrackColor = Rule,
    ),
    modifier = modifier
      .minimumInteractiveComponentSize()
      .then(
        if (contentDescription != null) {
          Modifier.semantics { this.contentDescription = contentDescription }
        } else Modifier,
      ),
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
  val colors = LocalSonoraColors.current
  val reducedMotion = rememberReducedMotion()
  val thumbHeightDp by animateDpAsState(
    targetValue = if (draggingFrac != null) 24.dp else 20.dp,
    animationSpec = tween(
      durationMillis = if (reducedMotion) 0 else 120,
      easing = FastOutSlowInEasing,
    ),
    label = "scrubThumbHeight",
  )

  Box(
    modifier = modifier
      .fillMaxWidth()
      .height(48.dp)
      .semantics {
        contentDescription = "Playback position"
        progressBarRangeInfo = ProgressBarRangeInfo(shownFrac, 0f..1f)
        setProgress { target ->
          if (duration > 0.0) {
            onSeek(target.coerceIn(0f, 1f).toDouble() * duration)
            true
          } else {
            false
          }
        }
      }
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
      drawLine(colors.rule, Offset(0f, cy), Offset(size.width, cy), strokeWidth = 4.dp.toPx(), cap = StrokeCap.Round)
      val headX = size.width * shownFrac
      if (shownFrac > 0f) {
        drawLine(colors.signal, Offset(0f, cy), Offset(headX, cy), strokeWidth = 4.dp.toPx(), cap = StrokeCap.Round)
      }
      val thumbH = thumbHeightDp.toPx()
      drawRoundRect(
        color = colors.ink,
        topLeft = Offset(
          (headX - 3.5.dp.toPx()).coerceIn(0f, (size.width - 7.dp.toPx()).coerceAtLeast(0f)),
          cy - thumbH * 0.5f,
        ),
        size = Size(7.dp.toPx(), thumbH),
        cornerRadius = CornerRadius(2.5.dp.toPx()),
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
  val glyphColor = OnSignal
  val reducedMotion = rememberReducedMotion()
  val interactionSource = remember { MutableInteractionSource() }
  Surface(
    onClick = onClick,
    interactionSource = interactionSource,
    shape = CircleShape,
    color = Signal,
    border = BorderStroke(1.dp, Signal),
    modifier = modifier
      .size(64.dp)
      .atelierPressScale(enabled = true, interactionSource = interactionSource)
      .semantics {
        contentDescription = if (isPlaying) "Pause" else "Play"
        role = Role.Button
      },
  ) {
    Box(contentAlignment = Alignment.Center, modifier = Modifier.fillMaxSize()) {
      AnimatedContent(
        targetState = isPlaying,
        transitionSpec = {
          if (reducedMotion) {
            EnterTransition.None togetherWith ExitTransition.None
          } else {
            (fadeIn(tween(160, easing = FastOutSlowInEasing)) +
              scaleIn(initialScale = 0.84f, animationSpec = tween(160, easing = FastOutSlowInEasing)))
              .togetherWith(
                fadeOut(tween(120, easing = FastOutSlowInEasing)) +
                  scaleOut(targetScale = 0.84f, animationSpec = tween(120, easing = FastOutSlowInEasing)),
              )
          }
        },
        label = "playPauseDialSwap",
      ) { playing ->
        Canvas(modifier = Modifier.size(26.dp)) {
          if (playing) {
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
            // Optically centered play triangle (centroid right on 0.50, 0.50)
            val path = Path().apply {
              moveTo(size.width * 0.32f, size.height * 0.16f)
              lineTo(size.width * 0.86f, size.height * 0.50f)
              lineTo(size.width * 0.32f, size.height * 0.84f)
              close()
            }
            drawPath(path, color = glyphColor)
          }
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
  contentDescription: String? = null,
  stateDescription: String? = null,
) {
  val isActive = activeAccent != null
  Surface(
    onClick = onClick,
    shape = RoundedCornerShape(8.dp),
    color = if (isActive) SurfaceAlt else Ground,
    border = BorderStroke(1.dp, activeAccent ?: Rule),
    modifier = modifier
      .sizeIn(minWidth = 48.dp, minHeight = 48.dp)
      .semantics {
        role = Role.Button
        if (contentDescription != null) this.contentDescription = contentDescription
        if (stateDescription != null) this.stateDescription = stateDescription
      },
  ) {
    Column(
      horizontalAlignment = Alignment.CenterHorizontally,
      verticalArrangement = Arrangement.Center,
      modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
    ) {
      Text(
        text = label,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = if (isActive) FontWeight.Bold else FontWeight.SemiBold,
        color = activeAccent ?: InkDim,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
      )
      if (activeAccent != null) {
        Spacer(Modifier.height(3.dp))
        Box(
          modifier = Modifier
            .size(4.dp)
            .clip(CircleShape)
            .background(activeAccent),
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
  val colors = LocalSonoraColors.current
  val isStandby = remember(visualizer) {
    val count = minOf(48, visualizer.size)
    var quiet = true
    for (i in 0 until count) {
      if (visualizer[i] > 0.008f) {
        quiet = false
        break
      }
    }
    quiet
  }

  Box(
    modifier = modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(10.dp))
      .background(Well)
      .border(1.dp, Rule, RoundedCornerShape(10.dp))
      .padding(horizontal = 14.dp, vertical = 12.dp)
      .semantics {
        contentDescription = if (isStandby) {
          "Live frequency spectrum analyzer, standby"
        } else {
          "Live 48-band frequency spectrum analyzer, active"
        }
      },
  ) {
    Column(modifier = Modifier.fillMaxWidth()) {
      Box(
        modifier = Modifier
          .fillMaxWidth()
          .height(144.dp),
        contentAlignment = Alignment.Center,
      ) {
      Canvas(modifier = Modifier.fillMaxSize()) {
        val bands = 48
        val padTop = 6.dp.toPx()
        val padBot = 4.dp.toPx()
        val plotH = (size.height - padTop - padBot).coerceAtLeast(12f)
        val baseY = padTop + plotH

        // Calibrated 0 / -20 / -40 / -60 dB hairline grid
        for (i in 0..3) {
          val y = padTop + plotH * (i / 3f)
          drawLine(colors.rule.copy(alpha = 0.55f), Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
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
              colors.signal.copy(alpha = if (colors.isDark) 0.30f else 0.22f),
              colors.ink.copy(alpha = if (colors.isDark) 0.04f else 0.05f),
            ),
            startY = padTop,
            endY = baseY,
          ),
        )

        drawPath(
          path = linePath,
          color = colors.ink,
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
              color = colors.signal,
              start = Offset((cx - markerHalf).coerceAtLeast(0f), py),
              end = Offset((cx + markerHalf).coerceAtMost(size.width), py),
              strokeWidth = 1.6.dp.toPx(),
              cap = StrokeCap.Round,
            )
          }
        }
      }

      if (isStandby) {
        Box(
          modifier = Modifier
            .clip(RoundedCornerShape(4.dp))
            .background(Surface.copy(alpha = 0.88f))
            .border(1.dp, Rule, RoundedCornerShape(4.dp))
            .padding(horizontal = 10.dp, vertical = 5.dp),
        ) {
          Text(
            text = "STANDBY · PLAY AUDIO FOR LIVE FFT",
            style = MaterialTheme.typography.labelSmall,
            color = InkMute,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
          )
        }
      }
    }
    Spacer(Modifier.height(8.dp))
    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
      listOf("24Hz", "100Hz", "500Hz", "2kHz", "8kHz", "20kHz").forEach { lbl ->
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
}

@Composable
fun ChannelMeterBar(
  label: String,
  peak: Float,
  rms: Float,
  hold: Float,
  modifier: Modifier = Modifier,
) {
  val colors = LocalSonoraColors.current
  val pk = peak.coerceIn(0f, 1f)
  val r = rms.coerceIn(0f, 1f)
  val h = hold.coerceIn(0f, 1f)
  val dbStr = if (pk > 0.0002f) String.format("%+5.1f", 20f * log10(pk)) else "  -∞ "

  Row(
    modifier = modifier
      .fillMaxWidth()
      .semantics(mergeDescendants = true) {
        contentDescription = "$label level ${if (pk > 0.0002f) String.format("%.1f dB", 20f * log10(pk)) else "silent"}"
      },
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Text(
      text = label,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.Bold,
      color = InkDim,
      maxLines = 1,
      modifier = Modifier.widthIn(min = 34.dp),
    )
    Spacer(Modifier.width(6.dp))
    Canvas(
      modifier = Modifier
        .weight(1f)
        .height(12.dp)
        .clip(RoundedCornerShape(3.dp))
        .background(Well)
        .border(1.dp, Rule, RoundedCornerShape(3.dp)),
    ) {
      if (pk > 0.001f) {
        val col = if (pk > 0.92f) colors.alert else if (pk > 0.72f) colors.signal else colors.ruleStrong
        drawRect(col, Offset.Zero, Size(size.width * pk, size.height))
      }
      if (r > 0.001f) {
        drawRect(colors.mint, Offset.Zero, Size(size.width * r, size.height))
      }
      if (h > 0.02f) {
        val hx = size.width * h
        drawLine(colors.ink, Offset(hx, 0f), Offset(hx, size.height), strokeWidth = 1.5.dp.toPx())
      }
    }
    Spacer(Modifier.width(8.dp))
    Text(
      text = dbStr,
      style = MaterialTheme.typography.labelSmall,
      fontWeight = FontWeight.Medium,
      color = if (pk > 0.92f) Alert else InkMute,
      maxLines = 1,
      softWrap = false,
      modifier = Modifier.widthIn(min = 48.dp),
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
      .padding(vertical = 4.dp),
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
        .size(48.dp)
        .clickable(role = Role.Switch) { onToggleMute() }
        .semantics(mergeDescendants = true) {
          contentDescription = "$label mute"
          stateDescription = if (muted) "Muted" else "Active"
        },
    ) {
      Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
          .size(38.dp)
          .clip(RoundedCornerShape(6.dp))
          .background(if (muted) Alert.copy(alpha = 0.2f) else SurfaceAlt)
          .border(1.dp, if (muted) Alert else Rule, RoundedCornerShape(6.dp)),
      ) {
        Text(
          text = "M",
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          color = if (muted) Alert else InkDim,
        )
      }
    }
    Box(
      contentAlignment = Alignment.Center,
      modifier = Modifier
        .size(48.dp)
        .clickable(role = Role.Switch) { onToggleSolo() }
        .semantics(mergeDescendants = true) {
          contentDescription = "$label solo"
          stateDescription = if (solo) "Solo active" else "Not solo"
        },
    ) {
      Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
          .size(38.dp)
          .clip(RoundedCornerShape(6.dp))
          .background(if (solo) Brass.copy(alpha = 0.2f) else SurfaceAlt)
          .border(1.dp, if (solo) Brass else Rule, RoundedCornerShape(6.dp)),
      ) {
        Text(
          text = "S",
          style = MaterialTheme.typography.labelSmall,
          fontWeight = FontWeight.Bold,
          color = if (solo) Brass else InkDim,
        )
      }
    }
  }
}

// ── Shared Material 3 Helpers (Segmented Bar, Confirm Dialog, Help Sheet) ────

@Composable
fun SwissSegmentedBar(
  options: List<String>,
  selectedIndex: Int,
  onSelect: (Int) -> Unit,
  modifier: Modifier = Modifier,
) {
  val reducedMotion = rememberReducedMotion()
  val animDuration = if (reducedMotion) 0 else 140

  Row(
    modifier = modifier
      .fillMaxWidth()
      .clip(RoundedCornerShape(12.dp))
      .background(Ground)
      .border(1.dp, Rule, RoundedCornerShape(12.dp))
      .padding(5.dp),
    horizontalArrangement = Arrangement.spacedBy(6.dp),
  ) {
    options.forEachIndexed { idx, label ->
      val selected = idx == selectedIndex
      val pillFill by animateColorAsState(
        targetValue = if (selected) Surface else Color.Transparent,
        animationSpec = tween(durationMillis = animDuration, easing = FastOutSlowInEasing),
        label = "segmentPillFill",
      )
      Surface(
        onClick = { onSelect(idx) },
        shape = RoundedCornerShape(8.dp),
        color = pillFill,
        border = if (selected) BorderStroke(1.dp, Signal) else null,
        modifier = Modifier
          .weight(1f)
          .heightIn(min = 44.dp)
          .semantics {
            this.selected = selected
            role = Role.Tab
          },
      ) {
        Box(
          contentAlignment = Alignment.Center,
          modifier = Modifier.padding(horizontal = 10.dp, vertical = 10.dp),
        ) {
          Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            color = if (selected) Ink else InkDim,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
          )
        }
      }
    }
  }
}

@Composable
fun SwissConfirmDialog(
  title: String,
  message: String,
  confirmLabel: String,
  destructive: Boolean = true,
  onConfirm: () -> Unit,
  onDismiss: () -> Unit,
) {
  AlertDialog(
    onDismissRequest = onDismiss,
    containerColor = Surface,
    titleContentColor = Ink,
    textContentColor = InkDim,
    shape = RoundedCornerShape(8.dp),
    title = {
      Text(
        text = title,
        style = MaterialTheme.typography.titleLarge,
        color = Ink,
      )
    },
    text = {
      Text(
        text = message,
        style = MaterialTheme.typography.bodyMedium,
        color = InkDim,
      )
    },
    confirmButton = {
      SwissPrimaryButton(
        label = confirmLabel,
        fillColor = if (destructive) Alert else Signal,
        textColor = OnSignal,
        onClick = onConfirm,
      )
    },
    dismissButton = {
      SwissGhostButton(
        label = "CANCEL",
        onClick = onDismiss,
      )
    },
  )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SwissHelpBottomSheet(
  title: String,
  items: List<Pair<String, String>>,
  onDismiss: () -> Unit,
) {
  val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
  ModalBottomSheet(
    onDismissRequest = onDismiss,
    sheetState = sheetState,
    containerColor = Surface,
    contentColor = Ink,
    dragHandle = { BottomSheetDefaults.DragHandle(color = RuleStrong) },
  ) {
    Column(
      modifier = Modifier
        .fillMaxWidth()
        .padding(horizontal = 20.dp)
        .padding(bottom = 24.dp)
        .navigationBarsPadding(),
    ) {
      Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          text = title,
          style = MaterialTheme.typography.titleLarge,
          color = Ink,
          modifier = Modifier.weight(1f),
        )
        AtelierIconButton(
          icon = SonoraIconClose,
          contentDescription = "Close help",
          onClick = onDismiss,
          tint = InkDim,
          borderColor = null,
        )
      }
      Spacer(Modifier.height(8.dp))
      SwissHairline()
      Spacer(Modifier.height(12.dp))
      Column(
        modifier = Modifier
          .fillMaxWidth()
          .heightIn(max = 420.dp)
          .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(14.dp),
      ) {
        items.forEachIndexed { index, (heading, body) ->
          Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
              text = heading.uppercase(),
              style = MaterialTheme.typography.labelLarge,
              color = Signal,
            )
            Text(
              text = body,
              style = MaterialTheme.typography.bodyMedium,
              color = InkDim,
            )
          }
          if (index < items.lastIndex) {
            SwissHairline()
          }
        }
      }
    }
  }
}
