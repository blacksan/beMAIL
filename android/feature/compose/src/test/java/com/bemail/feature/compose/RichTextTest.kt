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
        assertEquals(listOf(StyleSpan(6, 12, BOLD)), RichText.adjust("hello world", "hello worXld", bold))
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

    private fun list(text: String, start: Int, end: Int = start, numbered: Boolean = true) =
        RichText.toggleList(text, emptyList(), start, end, numbered)

    @Test
    fun bulletsToggleOnTheCurrentLine() {
        assertEquals("a\n• b", list("a\nb", 3, numbered = false).text)
        assertEquals(5, list("a\nb", 3, numbered = false).start)
        assertEquals("a\nb", list("a\n• b", 5, numbered = false).text)
        assertEquals("• ", list("", 0, numbered = false).text)
    }

    @Test
    fun numbersFollowTheLines() {
        assertEquals("1. a\n2. b\n3. c", list("a\nb\nc", 0, 5).text)
        assertEquals("a\nb\nc", list("1. a\n2. b\n3. c", 0, 14).text)
        // Goes on from the line before, and the ones after move up.
        assertEquals("1. a\n2. b\n3. c", list("1. a\nb\n2. c", 5).text)
        assertEquals("1. a\nb\n1. c", list("1. a\n2. b\n3. c", 6).text)
        assertEquals("1. a\n• b\n1. c", list("1. a\n2. b\n3. c", 6, numbered = false).text)
        assertEquals("1. a\n2. b", list("• a\n• b", 0, 7).text)
    }

    @Test
    fun stylesStayOnTheirWords() {
        val edit = RichText.toggleList("a\nbold", listOf(StyleSpan(2, 6, BOLD)), 0, 6, numbered = true)
        assertEquals("1. a\n2. bold", edit.text)
        assertEquals(listOf(StyleSpan(8, 12, BOLD)), edit.spans)
        assertEquals(12, edit.end)
        val back = RichText.toggleList(edit.text, edit.spans, 0, 12, numbered = true)
        assertEquals(listOf(StyleSpan(2, 6, BOLD)), back.spans)
    }

    @Test
    fun aNewLineGoesOnWithTheList() {
        fun enter(text: String, cursor: Int) = RichText.continueList(text, emptyList(), cursor)
        assertEquals("1. a\n2. ", enter("1. a\n", 5)?.text)
        assertEquals(8, enter("1. a\n", 5)?.start)
        assertEquals("1. a\n2. \n3. b", enter("1. a\n\n2. b", 5)?.text)
        assertEquals("• a\n• ", enter("• a\n", 4)?.text)
        // Nothing after the marker: the list ends here.
        assertEquals("1. a\n", enter("1. a\n2. \n", 9)?.text)
        assertEquals(5, enter("1. a\n2. \n", 9)?.start)
        assertEquals(null, enter("a\n", 2))
        assertEquals("9. a\n10. ", enter("9. a\n", 5)?.text)
    }
}
