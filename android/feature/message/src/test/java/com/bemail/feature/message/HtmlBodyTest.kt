package com.bemail.feature.message

import org.junit.Assert.assertTrue
import org.junit.Test

class HtmlBodyTest {
    @Test
    fun documentForbidsLoadingAndUsesThemeColours() {
        val doc = wrapHtml("<p>x</p>", 0xFF112233.toInt(), 0xFF445566.toInt())
        assertTrue(doc.contains("default-src 'none'"))
        assertTrue(doc.contains("#112233"))
        assertTrue(doc.contains("#445566"))
        assertTrue(doc.contains("<p>x</p>"))
    }
}
