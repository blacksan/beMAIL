package com.bemail.core.designsystem

import androidx.compose.ui.graphics.Color
import com.bemail.core.designsystem.component.contrastRatio
import com.bemail.core.designsystem.theme.BeMailBrand
import org.junit.Assert.assertTrue
import org.junit.Test

class ContrastTest {
    private fun check(name: String, fg: Color, bg: Color, min: Float = 4.5f) {
        val ratio = contrastRatio(fg, bg)
        assertTrue("$name is $ratio, needs $min", ratio >= min)
    }

    @Test
    fun brandPairsMeetAa() {
        listOf(
            Triple("light", BeMailBrand.light, BeMailBrand.extended),
            Triple("dark", BeMailBrand.dark, BeMailBrand.extendedDark),
        ).forEach { (theme, s, x) ->
            listOf(s.background, s.surfaceContainerLow, x.bar, x.tonal).forEachIndexed { i, bg ->
                check("$theme text on surface $i", s.onSurface, bg)
                check("$theme muted text on surface $i", s.onSurfaceVariant, bg)
            }
            check("$theme primary text on card", s.primary, s.surfaceContainerLow)
            check("$theme on primary", s.onPrimary, s.primary)
            check("$theme selected", x.onSelected, x.selected)
            check("$theme fab", x.onFab, x.fab)
            check("$theme amber on card", s.secondary, s.surfaceContainerLow)
            check("$theme success on page", x.success, s.background)
            check("$theme error on bar", s.error, x.bar, 3f)
            check("$theme chip outline", s.outline, s.background, 3f)
            check("$theme field outline", s.outline, s.surfaceContainerLow, 3f)
        }
    }
}
