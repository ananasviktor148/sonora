package com.sonora.hiresplayer.ui.theme

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

@Immutable
data class SonoraColors(
  val ground: Color,
  val surface: Color,
  val surfaceAlt: Color,
  val well: Color,
  val rule: Color,
  val ruleStrong: Color,
  val ink: Color,
  val inkDim: Color,
  val inkMute: Color,
  val signal: Color,
  val onSignal: Color,
  val brass: Color,
  val mint: Color,
  val alert: Color,
  val isDark: Boolean,
)

// Atelier R1 Live Light (Alabaster) — WCAG AA >= 4.5:1 across Ground/Surface/SurfaceAlt/Well
val LightSonoraColors = SonoraColors(
  ground = Color(0xFFECEAE4),
  surface = Color(0xFFF6F4EF),
  surfaceAlt = Color(0xFFE3E0D8),
  well = Color(0xFFF4F1EB),
  rule = Color(0xFFD4D0C7),
  ruleStrong = Color(0xFFB8B3A8),
  ink = Color(0xFF1A1A18),
  inkDim = Color(0xFF4F4D47),
  inkMute = Color(0xFF5F5C54),
  signal = Color(0xFFB3380E),
  onSignal = Color(0xFFFFFFFF),
  brass = Color(0xFF875800),
  mint = Color(0xFF1B6E40),
  alert = Color(0xFFB82426),
  isDark = false,
)

// Atelier R1 Live Dark (Anodized Black) — WCAG AA >= 4.89:1 across Ground/Surface/SurfaceAlt/Well
val DarkSonoraColors = SonoraColors(
  ground = Color(0xFF151513),
  surface = Color(0xFF1E1E1B),
  surfaceAlt = Color(0xFF262622),
  well = Color(0xFF191916),
  rule = Color(0xFF2E2D28),
  ruleStrong = Color(0xFF48463F),
  ink = Color(0xFFF1EEE7),
  inkDim = Color(0xFFB8B4AA),
  inkMute = Color(0xFF969288),
  signal = Color(0xFFF06A3E),
  onSignal = Color(0xFF151513),
  brass = Color(0xFFE8AA4F),
  mint = Color(0xFF5EC269),
  alert = Color(0xFFF46B68),
  isDark = true,
)

val LocalSonoraColors = staticCompositionLocalOf { DarkSonoraColors }

val Ground: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.ground

val Surface: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.surface

val SurfaceAlt: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.surfaceAlt

val Well: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.well

val Rule: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.rule

val RuleStrong: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.ruleStrong

val Ink: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.ink

val InkDim: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.inkDim

val InkMute: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.inkMute

val Signal: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.signal

val OnSignal: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.onSignal

val Brass: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.brass

val Mint: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.mint

val Alert: Color
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.alert

val isAtelierDark: Boolean
  @Composable @ReadOnlyComposable get() = LocalSonoraColors.current.isDark
