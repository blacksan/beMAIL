package com.bemail.core.designsystem.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

/** A named light/dark pair plus the roles Material 3 does not have. */
@Immutable
data class Brand(
    val name: String,
    val light: ColorScheme,
    val dark: ColorScheme,
    val extended: ExtendedColors,
    val extendedDark: ExtendedColors,
)

@Immutable
data class ExtendedColors(
    val success: Color,
    /** Floating header, bottom bar and action pills. */
    val bar: Color,
    /** Unselected chips, tonal buttons, quoted text. */
    val tonal: Color,
    /** Selected chips and the selected tab. */
    val selected: Color,
    val onSelected: Color,
    val fab: Color,
    val onFab: Color,
    val cardOutline: Color,
    val cardHighlight: Color,
    val cardShadow: Color,
)

/** beMAIL: indigo ink with an amber accent, dark first (the EpubForge look). */
object BrandColors {
    val Indigo = Color(0xFF8FA2FF)
    val IndigoDeep = Color(0xFF3F51B5)
    val Amber = Color(0xFFF4B43A)
    val AmberDeep = Color(0xFF8A5A00)
    val Ink = Color(0xFF151A2E)
    val Night = Color(0xFF0B0E1A)
}

val BeMailBrand = Brand(
    name = "beMAIL",
    light = lightColorScheme(
        primary = BrandColors.IndigoDeep, onPrimary = Color.White,
        primaryContainer = Color(0xFFDDE1FF), onPrimaryContainer = Color(0xFF001257),
        secondary = BrandColors.AmberDeep, onSecondary = Color.White,
        secondaryContainer = Color(0xFFFFE3B0), onSecondaryContainer = Color(0xFF2B1A00),
        tertiary = Color(0xFF006A62), onTertiary = Color.White,
        tertiaryContainer = Color(0xFF9EF2E6), onTertiaryContainer = Color(0xFF00201D),
        error = Color(0xFFB3261E), onError = Color.White,
        errorContainer = Color(0xFFF9DEDC), onErrorContainer = Color(0xFF410E0B),
        background = Color(0xFFF3F4F9), onBackground = BrandColors.Ink,
        surface = Color(0xFFF3F4F9), onSurface = BrandColors.Ink,
        surfaceVariant = Color(0xFFE6E8F2), onSurfaceVariant = Color(0xFF555B72),
        surfaceTint = BrandColors.IndigoDeep,
        surfaceContainerLowest = Color.White, surfaceContainerLow = Color.White,
        surfaceContainer = Color.White, surfaceContainerHigh = Color(0xFFEDEEF5),
        surfaceContainerHighest = Color(0xFFE6E8F2),
        outline = Color(0xFF747A92), outlineVariant = Color(0xFFD4D7E4),
        inverseSurface = BrandColors.Ink, inverseOnSurface = Color.White,
        inversePrimary = BrandColors.Indigo, scrim = Color.Black,
    ),
    dark = darkColorScheme(
        primary = BrandColors.Indigo, onPrimary = Color(0xFF0B1452),
        primaryContainer = Color(0xFF26338A), onPrimaryContainer = Color(0xFFDDE1FF),
        secondary = BrandColors.Amber, onSecondary = Color(0xFF2B1A00),
        secondaryContainer = Color(0xFF4A3510), onSecondaryContainer = Color(0xFFFFE0A8),
        tertiary = Color(0xFF82D5CA), onTertiary = Color(0xFF003732),
        tertiaryContainer = Color(0xFF005049), onTertiaryContainer = Color(0xFF9EF2E6),
        error = Color(0xFFFF8A7A), onError = Color(0xFF4A0D06),
        errorContainer = Color(0xFF4A1C17), onErrorContainer = Color(0xFFFFDAD4),
        background = BrandColors.Night, onBackground = Color(0xFFE9EBF5),
        surface = BrandColors.Night, onSurface = Color(0xFFE9EBF5),
        surfaceVariant = Color(0xFF1C2238), onSurfaceVariant = Color(0xFF9AA2BE),
        surfaceTint = BrandColors.Indigo,
        surfaceContainerLowest = Color(0xFF06080F), surfaceContainerLow = Color(0xFF12172A),
        surfaceContainer = Color(0xFF12172A), surfaceContainerHigh = Color(0xFF181E34),
        surfaceContainerHighest = Color(0xFF1D2440),
        outline = Color(0xFF6A7290), outlineVariant = Color(0xFF262D47),
        inverseSurface = Color(0xFFE9EBF5), inverseOnSurface = BrandColors.Ink,
        inversePrimary = BrandColors.IndigoDeep, scrim = Color.Black,
    ),
    extended = ExtendedColors(
        success = Color(0xFF187346),
        bar = Color.White,
        tonal = Color(0xFFE6E8F2),
        selected = BrandColors.Ink,
        onSelected = Color.White,
        fab = Color(0xFFDDE1FF),
        onFab = Color(0xFF001257),
        cardOutline = BrandColors.Ink.copy(alpha = 0.08f),
        cardHighlight = Color.Transparent,
        cardShadow = BrandColors.Ink,
    ),
    extendedDark = ExtendedColors(
        success = Color(0xFF5BD69B),
        bar = Color(0xFF1D2440),
        tonal = Color(0xFF232B4A),
        selected = BrandColors.Indigo,
        onSelected = Color(0xFF0B1452),
        fab = BrandColors.Indigo,
        onFab = Color(0xFF0B1452),
        cardOutline = Color(0xFF9AA8D8).copy(alpha = 0.16f),
        cardHighlight = Color.White.copy(alpha = 0.07f),
        cardShadow = Color.Black,
    ),
)
