package com.bemail.feature.message

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.LinkAnnotation
import org.junit.Assert.assertEquals
import org.junit.Test

class LinksTest {
    private fun links(text: String) = withLinks(text, Color.Blue).let { marked ->
        assertEquals(text, marked.text)
        marked.getLinkAnnotations(0, text.length).map {
            val url = (it.item as LinkAnnotation.Url).url
            assertEquals(url, text.substring(it.start, it.end))
            url
        }
    }

    @Test
    fun webAddressesWithoutThePunctuationAround() {
        assertEquals(listOf("https://cr.icta.go.ke/"), links("Portal: https://cr.icta.go.ke/\n\nDo not reply."))
        assertEquals(listOf("http://a.test/x?y=1", "https://b.test"), links("See http://a.test/x?y=1, or (https://b.test)."))
        assertEquals(listOf("https://a.test/w_(x)"), links("https://a.test/w_(x)"))
        assertEquals(emptyList<String>(), links("No links, not even javascript:alert(1) or file:///etc."))
    }
}
