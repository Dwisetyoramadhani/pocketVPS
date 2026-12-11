package com.pocketvps.app.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

val PocketBg = Color(0xFF0B0F17)
val PocketSurface = Color(0xFF131B29)
val PocketSurfaceVariant = Color(0xFF1B2638)
val PocketBorder = Color(0xFF25344D)
val PocketEmerald = Color(0xFF10B981)
val PocketCyan = Color(0xFF38BDF8)
val PocketAmber = Color(0xFFF59E0B)
val PocketRed = Color(0xFFEF4444)
val PocketTerminalBg = Color(0xFF070A0F)
val PocketTextPrimary = Color(0xFFE5ECF6)
val PocketTextMuted = Color(0xFF93A4BD)

private val PocketDarkColorScheme = darkColorScheme(
    primary = PocketEmerald,
    onPrimary = Color(0xFF04261B),
    primaryContainer = Color(0xFF064E3B),
    onPrimaryContainer = Color(0xFFA7F3D0),
    secondary = PocketCyan,
    onSecondary = Color(0xFF082F49),
    secondaryContainer = Color(0xFF0C4A6E),
    onSecondaryContainer = Color(0xFFBAE6FD),
    tertiary = PocketAmber,
    background = PocketBg,
    onBackground = PocketTextPrimary,
    surface = PocketSurface,
    onSurface = PocketTextPrimary,
    surfaceVariant = PocketSurfaceVariant,
    onSurfaceVariant = PocketTextMuted,
    outline = PocketBorder,
    error = PocketRed,
    onError = Color.White,
    errorContainer = Color(0xFF450A0A),
    onErrorContainer = Color(0xFFFECACA),
)

private val PocketTypography = Typography(
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 22.sp,
        letterSpacing = (-0.2).sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
    ),
)

@Composable
fun PocketVPSTheme(
    content: @Composable () -> Unit,
) {
    MaterialTheme(
        colorScheme = PocketDarkColorScheme,
        typography = PocketTypography,
        content = content,
    )
}
