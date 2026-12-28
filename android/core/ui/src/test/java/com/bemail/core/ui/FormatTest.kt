package com.bemail.core.ui

import java.time.Instant
import java.time.ZoneOffset
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Test

class FormatTest {
    private val now = Instant.parse("2026-03-09T18:03:00Z")
    private fun at(s: String) = listTime(Instant.parse(s), now, ZoneOffset.UTC, Locale.UK)

    @Test
    fun timesDaysAndDates() {
        assertEquals("17:42", at("2026-03-09T17:42:00Z"))
        assertEquals("Sun", at("2026-03-08T12:00:00Z"))
        assertEquals("1 Mar", at("2026-03-01T12:00:00Z"))
        assertEquals("1 Mar 2025", at("2025-03-01T12:00:00Z"))
    }

    @Test
    fun sizes() {
        assertEquals("1.2 MB", fileSize(1_200_000))
        assertEquals("38 KB", fileSize(38_000))
    }
}
