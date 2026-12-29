package com.bemail.core.engine

import com.bemail.core.engine.ffi.CalendarDate
import com.bemail.core.engine.ffi.MailCoreInterface
import com.bemail.core.model.EventDraft
import com.bemail.core.model.EventTime
import com.bemail.core.model.Repeat
import com.bemail.core.model.RepeatKind
import java.lang.reflect.Proxy
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

class CalendarTest {
    @Test
    fun datesAndTimesGoThereAndBack() {
        assertEquals(CalendarDate(2027, 2u, 28u), LocalDate.of(2027, 2, 28).toFfi())
        val timed = EventTime.Timed(Instant.parse("2026-12-29T08:00:00Z"), Instant.parse("2026-12-29T09:00:00Z"), "Africa/Nairobi")
        val allDay = EventTime.AllDay(LocalDate.of(2026, 12, 31), LocalDate.of(2027, 1, 2))
        for (time in listOf(timed, allDay)) {
            val draft = EventDraft(
                4, 5, 6, "Title", "Place", "Notes", time,
                Repeat(RepeatKind.WEEKLY, 2, setOf(DayOfWeek.MONDAY, DayOfWeek.SUNDAY), LocalDate.of(2027, 6, 30)),
                listOf(0, 15, 1440),
            )
            assertEquals(draft, draft.toFfi().toModel())
        }
    }

    @Test
    fun weekdaysAreNumberedFromMonday() {
        val repeat = Repeat(RepeatKind.WEEKLY, weekdays = setOf(DayOfWeek.SUNDAY, DayOfWeek.MONDAY)).toFfi()
        assertArrayEquals(byteArrayOf(1, 7), repeat.weekdays)
    }

    @Test
    fun aRangeOfDaysStartsAndEndsWhereThoseDaysDoInTheZone() {
        val asked = mutableListOf<List<Any?>>()
        val core = Proxy.newProxyInstance(
            MailCoreInterface::class.java.classLoader,
            arrayOf(MailCoreInterface::class.java),
        ) { _, method, args ->
            check(method.name.startsWith("occurrences"))
            asked += args.toList()
            emptyList<Any>()
        } as MailCoreInterface
        val repository = EngineCalendarRepository(MailEngine(Dispatchers.Unconfined) { core })
        runBlocking {
            // British clocks go forward on 28 March 2027: that day is 23 hours long.
            repository.occurrences(LocalDate.of(2027, 3, 28), LocalDate.of(2027, 3, 29), ZoneId.of("Europe/London"))
        }
        val (from, to, zone) = asked.single()
        assertEquals(Instant.parse("2027-03-28T00:00:00Z").epochSecond, from)
        assertEquals(Instant.parse("2027-03-28T23:00:00Z").epochSecond, to)
        assertEquals("Europe/London", zone)
    }
}
