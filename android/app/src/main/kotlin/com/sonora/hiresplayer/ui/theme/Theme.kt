package com.sonora.hiresplayer.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable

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
  atelierDarkMode = isDark

  val colorScheme = if (isDark) {
    darkColorScheme(
      primary = Signal,
      onPrimary = Ground,
      secondary = Brass,
      onSecondary = Ground,
      tertiary = Mint,
      background = Ground,
      onBackground = Ink,
      surface = Surface,
      onSurface = Ink,
      surfaceVariant = SurfaceAlt,
      onSurfaceVariant = InkDim,
      outline = Rule,
      outlineVariant = RuleStrong,
      error = Alert,
      onError = Ink,
    )
  } else {
    lightColorScheme(
      primary = Signal,
      onPrimary = Surface,
      secondary = Brass,
      onSecondary = Surface,
      tertiary = Mint,
      background = Ground,
      onBackground = Ink,
      surface = Surface,
      onSurface = Ink,
      surfaceVariant = SurfaceAlt,
      onSurfaceVariant = InkDim,
      outline = Rule,
      outlineVariant = RuleStrong,
      error = Alert,
      onError = Surface,
    )
  }

  MaterialTheme(
    colorScheme = colorScheme,
    typography = SonoraTypography,
    content = content,
  )
}
