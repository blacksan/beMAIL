package com.bemail.feature.calendar

import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.Occurrence
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import org.junit.Assert.assertEquals
import org.junit.Test

class UpcomingTest {
    private val zone = ZoneId.of("Africa/Nairobi")
    private val today = LocalDate.of(2026, 12, 30)
    private val now = at(today, "09:30")

    private fun at(day: LocalDate, time: String): Instant = day.atTime(LocalTime.parse(time)).atZone(zone).toInstant()

    private fun event(title: String, day: LocalDate, from: String, to: String, last: LocalDate = day, place: String = "", cancelled: Boolean = false) =
        Occurrence(
            title.hashCode().toLong(), 0, 1, at(day, from), at(last, to), day, last,
            allDay = false, title = title, location = place, cancelled = cancelled,
        )

    private fun shown(vararg events: Occurrence, most: Int = 40) =
        upcoming(events.toList(), listOf(CalendarInfo(1, "a", "Work", 0xFF112233)), now, zone, today.plusDays(30), most)
            .map { day -> day.date to day.rows.map { it.title } }

    @Test
    fun whatIsOverOrCancelledIsLeftOut() {
        val days = shown(
            event("Over", today, "08:00", "09:00"),
            event("Running", today, "09:00", "10:00"),
            event("Cancelled", today, "11:00", "12:00", cancelled = true),
            event("Next week", today.plusDays(7), "10:00", "11:00"),
            event("Too far", today.plusDays(30), "10:00", "11:00"),
        )
        assertEquals(listOf(today to listOf("Running"), today.plusDays(7) to listOf("Next week")), days)
    }

    @Test
    fun aLongEventStartsAtToday() {
        val days = shown(event("Trip", today.minusDays(2), "10:00", "12:00", last = today.plusDays(1)))
        assertEquals(listOf(today, today.plusDays(1)), days.map { it.first })
    }

    @Test
    fun noMoreRowsThanAskedFor() {
        val events = (0L..4L).map { event("E$it", today.plusDays(it), "20:00", "21:00") }.toTypedArray()
        assertEquals(3, shown(*events, most = 3).size)
    }

    @Test
    fun aMeetingAddressBecomesItsServer() {
        val event = event("Webex", today, "10:00", "11:00", place = "https://icta.webex.com/icta/j.php?MTID=m202f")
        val row = upcoming(listOf(event), emptyList(), now, zone, today.plusDays(1), 5).single().rows.single()
        assertEquals("icta.webex.com", row.subtitle)
    }

    @Test
    fun itTurnsWhenAnEventEndsOrTheDayDoes() {
        val events = listOf(event("Over", today, "08:00", "09:00"), event("A", today, "09:00", "10:00"), event("B", today, "12:00", "13:00"))
        assertEquals(at(today, "10:00").plusSeconds(1), nextTurn(events, now, zone))
        assertEquals(at(today.plusDays(1), "00:00").plusSeconds(1), nextTurn(emptyList(), now, zone))
    }
}
