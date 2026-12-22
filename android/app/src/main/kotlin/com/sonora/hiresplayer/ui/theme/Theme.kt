package com.sonora.hiresplayer.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider

@Composable
fun SonoraTheme(
  themeMode: String = "System",
  content: @Composable () -> Unit,
) {
  val sysDark = isSystemInDarkTheme()
  val isDark = when (themeMode) {
    "Light" -> false
    "Dark" -> true
    else -> sysDark
  }
  val palette = if (isDark) DarkSonoraColors else LightSonoraColors

  val colorScheme = if (isDark) {
    darkColorScheme(
      primary = palette.signal,
      onPrimary = palette.onSignal,
      primaryContainer = palette.surfaceAlt,
      onPrimaryContainer = palette.ink,
      secondary = palette.brass,
      onSecondary = palette.onSignal,
      secondaryContainer = palette.surfaceAlt,
      onSecondaryContainer = palette.ink,
      tertiary = palette.mint,
      onTertiary = palette.onSignal,
      background = palette.ground,
      onBackground = palette.ink,
      surface = palette.surface,
      onSurface = palette.ink,
      surfaceVariant = palette.surfaceAlt,
      onSurfaceVariant = palette.inkDim,
      surfaceContainer = palette.surface,
      surfaceContainerHigh = palette.surfaceAlt,
      surfaceContainerLowest = palette.well,
      outline = palette.rule,
      outlineVariant = palette.ruleStrong,
      error = palette.alert,
      onError = palette.onSignal,
      inverseSurface = palette.ink,
      inverseOnSurface = palette.ground,
      inversePrimary = palette.signal,
    )
  } else {
    lightColorScheme(
      primary = palette.signal,
      onPrimary = palette.onSignal,
      primaryContainer = palette.surfaceAlt,
      onPrimaryContainer = palette.ink,
      secondary = palette.brass,
      onSecondary = palette.onSignal,
      secondaryContainer = palette.surfaceAlt,
      onSecondaryContainer = palette.ink,
      tertiary = palette.mint,
      onTertiary = palette.onSignal,
      background = palette.ground,
      onBackground = palette.ink,
      surface = palette.surface,
      onSurface = palette.ink,
      surfaceVariant = palette.surfaceAlt,
      onSurfaceVariant = palette.inkDim,
      surfaceContainer = palette.surface,
      surfaceContainerHigh = palette.surfaceAlt,
      surfaceContainerLowest = palette.well,
      outline = palette.rule,
      outlineVariant = palette.ruleStrong,
      error = palette.alert,
      onError = palette.onSignal,
      inverseSurface = palette.ink,
      inverseOnSurface = palette.ground,
      inversePrimary = palette.signal,
    )
  }

  CompositionLocalProvider(LocalSonoraColors provides palette) {
    MaterialTheme(
      colorScheme = colorScheme,
      typography = SonoraTypography,
      content = content,
    )
  }
}
