package com.bemail.core.designsystem.theme

import android.content.Context
import android.os.Build
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

val LocalExtendedColors = staticCompositionLocalOf { BeMailBrand.extended }

/** beMAIL's colours, or the wallpaper's where Android has them. Also for what is drawn outside the app. */
fun appColours(context: Context, darkTheme: Boolean, wallpaper: Boolean): ColorScheme {
    val dynamic = wallpaper && supportsDynamicTheming()
    return when {
        dynamic && darkTheme -> dynamicDarkColorScheme(context).let {
            it.copy(background = it.surfaceContainerLowest, surface = it.surfaceContainerLowest, surfaceContainerLow = it.surfaceContainer)
        }
        dynamic -> dynamicLightColorScheme(context).let {
            it.copy(background = it.surfaceContainer, surface = it.surfaceContainer, surfaceContainerLow = Color.White)
        }
        darkTheme -> BeMailBrand.dark
        else -> BeMailBrand.light
    }
}

/** Material 3 Expressive with the beMAIL brand; wallpaper colours are opt-in. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AppTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    dynamicColor: Boolean = false,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val dynamic = dynamicColor && supportsDynamicTheming()
    val scheme = appColours(context, darkTheme, dynamicColor)
    val base = if (darkTheme) BeMailBrand.extendedDark else BeMailBrand.extended
    val extended = if (!dynamic) base else base.copy(
        bar = if (darkTheme) scheme.surfaceContainerHighest else Color.White,
        tonal = scheme.surfaceContainerHighest,
        selected = if (darkTheme) scheme.primary else scheme.inverseSurface,
        onSelected = if (darkTheme) scheme.onPrimary else scheme.inverseOnSurface,
        fab = if (darkTheme) scheme.primary else scheme.primaryContainer,
        onFab = if (darkTheme) scheme.onPrimary else scheme.onPrimaryContainer,
    )
    CompositionLocalProvider(LocalExtendedColors provides extended) {
        MaterialExpressiveTheme(
            colorScheme = scheme,
            motionScheme = MotionScheme.expressive(),
            shapes = AppShapes,
            typography = AppTypography,
            content = content,
        )
    }
}

object AppTheme {
    val extended: ExtendedColors
        @Composable @ReadOnlyComposable get() = LocalExtendedColors.current

    val isDark: Boolean
        @Composable @ReadOnlyComposable get() = MaterialTheme.colorScheme.background.red < 0.5f
}

@ChecksSdkIntAtLeast(api = Build.VERSION_CODES.S)
fun supportsDynamicTheming(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
