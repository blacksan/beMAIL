package com.bemail.feature.compose

import com.bemail.core.model.StyleSpan
import com.bemail.core.model.TextStyleKind.BOLD
import org.junit.Assert.assertEquals
import org.junit.Test

class RichTextTest {
    private val bold = listOf(StyleSpan(6, 11, BOLD))

    @Test
    fun spansFollowEdits() {
        assertEquals(listOf(StyleSpan(9, 14, BOLD)), RichText.adjust("hello world", "oh hello world", bold))
        assertEquals(listOf(StyleSpan(6, 12, BOLD)), RichText.adjust("hello world", "hello worlds", listOf(StyleSpan(6, 12, BOLD))))
        assertEquals(emptyList<StyleSpan>(), RichText.adjust("hello world", "hello ", bold))
        assertEquals(bold, RichText.adjust("hello world", "hello world!", bold))
    }

    @Test
    fun toggleAddsMergesAndSplits() {
        assertEquals(listOf(StyleSpan(0, 11, BOLD)), RichText.toggle(bold, 0, 6, BOLD))
        assertEquals(
            listOf(StyleSpan(6, 8, BOLD), StyleSpan(9, 11, BOLD)),
            RichText.toggle(bold, 8, 9, BOLD),
        )
        assertEquals(emptyList<StyleSpan>(), RichText.toggle(bold, 6, 11, BOLD))
    }

    @Test
    fun bulletsToggleOnTheCurrentLine() {
        assertEquals("a\n• b" to 5, RichText.toggleBullet("a\nb", 3))
        assertEquals("a\nb" to 3, RichText.toggleBullet("a\n• b", 5))
        assertEquals("• " to 2, RichText.toggleBullet("", 0))
    }
}
