package org.onebusaway.pocket.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import org.onebusaway.pocket.model.ArrivalTone

/**
 * OneBusAway Pocket's few colours, the iPhone app's: text colours keep at
 * least 4.5:1 contrast (WCAG AA) on the backgrounds they're drawn on.
 */
@Immutable
data class PocketColors(
    /** OBA green, behind white text: buttons, pins, chips. The same in light and dark. */
    val brandFill: Color,
    val onBrandFill: Color,
    val early: Color,
    val late: Color,
    val onTime: Color,
    val scheduled: Color,
    /** Secondary text: the system grey is lighter than 4.5:1 on white. */
    val secondaryText: Color,
    /** Cards on the panel under the map. */
    val card: Color,
    /** The panel under the map, behind its cards. */
    val panel: Color,
    /** Stop pins on the map: OBA green, brighter on the dark map so they stand out from it. */
    val pin: Color,
    /** Dark mode: the map uses OpenFreeMap's dark style. */
    val isDark: Boolean,
) {
    fun tone(tone: ArrivalTone): Color = when (tone) {
        ArrivalTone.Early -> early
        ArrivalTone.Late -> late
        ArrivalTone.OnTime -> onTime
        ArrivalTone.Scheduled, ArrivalTone.Muted -> scheduled
    }
}

private val Brand = Color(0xFF3B6E1A)

val LightPocketColors = PocketColors(
    brandFill = Brand,
    onBrandFill = Color.White,
    early = Color(0xFFC0262D),
    late = Color(0xFF1F5FBF),
    onTime = Color(0xFF1E7B34),
    scheduled = Color(0xFF5E5E63),
    secondaryText = Color(0xFF5E5E63),
    card = Color.White,
    panel = Color(0xFFF2F2F5),
    pin = Brand,
    isDark = false,
)

val DarkPocketColors = PocketColors(
    brandFill = Brand,
    onBrandFill = Color.White,
    early = Color(0xFFFF7B80),
    late = Color(0xFF7AB4FF),
    onTime = Color(0xFF5DD47A),
    scheduled = Color(0xFFAEAEB2),
    secondaryText = Color(0xFFAEAEB2),
    card = Color(0xFF1C1C1E),
    panel = Color(0xFF000000),
    // 3.3:1 behind the pins' white bus, 4.6:1 on the dark map's streets.
    pin = Color(0xFF5C9A2E),
    isDark = true,
)

private val LightScheme = lightColorScheme(
    primary = Brand,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD5EBC4),
    onPrimaryContainer = Color(0xFF0E2400),
    secondary = Brand,
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFD5EBC4),
    onSecondaryContainer = Color(0xFF0E2400),
    error = Color(0xFFC0262D),
    onSurfaceVariant = Color(0xFF5E5E63),
    background = Color.White,
    surface = Color.White,
)

private val DarkScheme = darkColorScheme(
    // The accent: light green text on dark.
    primary = Color(0xFF8BC766),
    onPrimary = Color(0xFF0E2400),
    primaryContainer = Color(0xFF2E5714),
    onPrimaryContainer = Color(0xFFD5EBC4),
    secondary = Color(0xFF8BC766),
    onSecondary = Color(0xFF0E2400),
    secondaryContainer = Color(0xFF2E5714),
    onSecondaryContainer = Color(0xFFD5EBC4),
    error = Color(0xFFFF7B80),
    onSurfaceVariant = Color(0xFFAEAEB2),
    background = Color(0xFF000000),
    surface = Color(0xFF000000),
    surfaceContainerLow = Color(0xFF1C1C1E),
    surfaceContainer = Color(0xFF1C1C1E),
    surfaceContainerHigh = Color(0xFF2C2C2E),
)

val LocalPocketColors = staticCompositionLocalOf { LightPocketColors }

/** The app's colours, beside Material's. */
val pocketColors: PocketColors
    @Composable get() = LocalPocketColors.current

@Composable
fun PocketTheme(darkTheme: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalPocketColors provides if (darkTheme) DarkPocketColors else LightPocketColors) {
        MaterialTheme(colorScheme = if (darkTheme) DarkScheme else LightScheme, content = content)
    }
}
