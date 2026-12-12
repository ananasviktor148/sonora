package com.sonora.hiresplayer.ui.theme

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color

// Atelier R1 Live Light (Alabaster) & Dark (Anodized Black) Palette — synced with OS theme
var atelierDarkMode by mutableStateOf(true)

val Ground: Color
  get() = if (atelierDarkMode) Color(0xFF151513) else Color(0xFFECEAE4)

val Surface: Color
  get() = if (atelierDarkMode) Color(0xFF1E1E1B) else Color(0xFFF6F4EF)

val SurfaceAlt: Color
  get() = if (atelierDarkMode) Color(0xFF262622) else Color(0xFFE3E0D8)

val Well: Color
  get() = if (atelierDarkMode) Color(0xFF191916) else Color(0xFFF4F1EB)

val Rule: Color
  get() = if (atelierDarkMode) Color(0xFF2C2B27) else Color(0xFFD4D0C7)

val RuleStrong: Color
  get() = if (atelierDarkMode) Color(0xFF42403A) else Color(0xFFC4BFB5)

val Ink: Color
  get() = if (atelierDarkMode) Color(0xFFF1EEE7) else Color(0xFF1A1A18)

val InkDim: Color
  get() = if (atelierDarkMode) Color(0xFFABA79D) else Color(0xFF5A5852)

val InkMute: Color
  get() = if (atelierDarkMode) Color(0xFF7A776E) else Color(0xFF8A877E)

val Signal: Color
  get() = if (atelierDarkMode) Color(0xFFEA5B2D) else Color(0xFFE45224)

val Brass: Color
  get() = if (atelierDarkMode) Color(0xFFE8A54B) else Color(0xFFC48418)

val Mint: Color
  get() = if (atelierDarkMode) Color(0xFF4CAF50) else Color(0xFF2E8B57)

val Alert: Color
  get() = if (atelierDarkMode) Color(0xFFEF5350) else Color(0xFFD63638)
