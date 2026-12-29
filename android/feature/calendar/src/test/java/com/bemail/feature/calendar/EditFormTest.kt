package com.bemail.feature.calendar

import com.bemail.core.model.EventDraft
import com.bemail.core.model.EventTime
import com.bemail.core.model.Repeat
import com.bemail.core.model.RepeatKind
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import org.junit.Assert.assertEquals
import org.junit.Test

private val NAIROBI = ZoneId.of("Africa/Nairobi")
private val LONDON = ZoneId.of("Europe/London")

class EditFormTest {
    private val day = LocalDate.of(2026, 12, 29)

    private fun new(zone: ZoneId = NAIROBI) = EditForm.new(day, LocalDateTime.of(2026, 12, 29, 8, 20), zone, 1)

    private fun timed(start: String, end: String, zone: String = "Africa/Nairobi") = EventDraft(
        1, 0, 1, "A", "", "", EventTime.Timed(Instant.parse(start), Instant.parse(end), zone),
    )

    @Test
    fun aNewEventIsAtTheNextFullHour() {
        val form = new()
        assertEquals(9 * 60, form.startMinute)
        assertEquals(10 * 60, form.endMinute)
        assertEquals(
            EventTime.Timed(Instant.parse("2026-12-29T06:00:00Z"), Instant.parse("2026-12-29T07:00:00Z"), "Africa/Nairobi"),
            form.time(),
        )
    }

    @Test
    fun movingTheStartKeepsTheLength() {
        val form = new().withEnd(minute = 11 * 60 + 30).withStart(minute = 23 * 60)
        assertEquals("2026-12-30", form.endDay)
        assertEquals(60 + 30, form.endMinute)
        val later = form.withStart(day = day.plusDays(5))
        assertEquals("2027-01-04", later.endDay)
        assertEquals(90, later.endMinute)
    }

    @Test
    fun movingTheStartOfAllDayEventsKeepsTheNumberOfDays() {
        val form = new().withAllDay(true).withEnd(day = day.plusDays(2)).withStart(day = day.plusDays(10))
        assertEquals(EventTime.AllDay(LocalDate.of(2027, 1, 8), LocalDate.of(2027, 1, 10)), form.time())
    }

    @Test
    fun theEndNeverComesBeforeTheStart() {
        val form = new()
        assertEquals(form.startMinute, form.withEnd(minute = 60).endMinute)
        assertEquals(form.startDay, form.withEnd(day = day.minusDays(1)).endDay)
        assertEquals(form.startDay, form.withAllDay(true).withEnd(day = day.minusDays(1)).endDay)
    }

    @Test
    fun timesAreShownInThePhonesZoneAndUntouchedOnesKeptExactly() {
        val draft = timed("2026-12-29T08:00:00Z", "2026-12-29T09:30:00Z", "Europe/London")
        val form = EditForm.of(draft, NAIROBI)
        assertEquals(11 * 60, form.startMinute)
        assertEquals(draft.time, form.time())
    }

    @Test
    fun aTimeThatHappensTwiceStaysTheOneItWas() {
        // 01:30 on the day British clocks go back happens twice; this is the second time.
        val draft = timed("2026-10-25T01:30:00Z", "2026-10-25T02:30:00Z", "Europe/London")
        val form = EditForm.of(draft, LONDON)
        assertEquals(draft.time, form.copy(title = "B").time())
    }

    @Test
    fun aTimeTheClocksSkipMovesOn() {
        val form = new(LONDON).withStart(day = LocalDate.of(2027, 3, 28), minute = 60 + 30)
        val time = form.time() as EventTime.Timed
        assertEquals(Instant.parse("2027-03-28T01:30:00Z"), time.start)
        // The end never ends up before the start.
        assert(time.end >= time.start)
    }

    @Test
    fun weekdaysFollowTheStartUnlessMoreWereChosen() {
        val weekly = new().withKind(RepeatKind.WEEKLY)
        assertEquals(setOf(DayOfWeek.TUESDAY), weekly.repeatDays)
        assertEquals(setOf(DayOfWeek.WEDNESDAY), weekly.withStart(day = day.plusDays(1)).repeatDays)
        val two = weekly.toggleWeekday(DayOfWeek.FRIDAY)
        assertEquals(setOf(DayOfWeek.TUESDAY, DayOfWeek.FRIDAY), two.repeatDays)
        assertEquals(two.repeatDays, two.withStart(day = day.plusDays(1)).repeatDays)
        // The last day cannot be taken away.
        assertEquals(setOf(DayOfWeek.TUESDAY), weekly.toggleWeekday(DayOfWeek.TUESDAY).repeatDays)
    }

    @Test
    fun aRuleFromElsewhereIsKeptAsItWas() {
        val draft = timed("2026-12-29T08:00:00Z", "2026-12-29T09:00:00Z").copy(
            repeat = Repeat(RepeatKind.CUSTOM, 2, setOf(DayOfWeek.MONDAY), LocalDate.of(2027, 6, 30)),
        )
        assertEquals(draft.repeat, EditForm.of(draft, NAIROBI).toDraft(1, 0).repeat)
    }
}
