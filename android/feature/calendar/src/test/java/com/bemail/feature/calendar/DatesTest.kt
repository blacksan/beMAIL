package com.bemail.feature.calendar

import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import org.junit.Assert.assertEquals
import org.junit.Test

class DatesTest {
    private val december = YearMonth.of(2026, 12)

    @Test
    fun theGridHoldsWholeWeeksFromTheChosenFirstDay() {
        val monday = monthGrid(december, DayOfWeek.MONDAY)
        assertEquals(LocalDate.of(2026, 11, 30), monday.first())
        assertEquals(LocalDate.of(2027, 1, 3), monday.last())
        assertEquals(35, monday.size)

        val sunday = monthGrid(december, DayOfWeek.SUNDAY)
        assertEquals(LocalDate.of(2026, 11, 29), sunday.first())
        assertEquals(LocalDate.of(2027, 1, 2), sunday.last())

        val saturday = monthGrid(december, DayOfWeek.SATURDAY)
        assertEquals(LocalDate.of(2026, 11, 28), saturday.first())
        assertEquals(LocalDate.of(2027, 1, 1), saturday.last())
    }

    @Test
    fun aMonthCanNeedFourOrSixWeeks() {
        assertEquals(28, monthGrid(YearMonth.of(2027, 2), DayOfWeek.MONDAY).size)
        assertEquals(42, monthGrid(YearMonth.of(2026, 8), DayOfWeek.MONDAY).size)
    }

    @Test
    fun pageNumbersGoThereAndBack() {
        assertEquals(december, Pages.month(Pages.ofMonth(december)))
        for (first in DayOfWeek.entries) {
            val day = LocalDate.of(2026, 12, 29)
            assertEquals(weekStart(day, first), Pages.week(Pages.ofWeek(day, first), first))
        }
    }

    @Test
    fun remindersAreSaidInTheLargestWholeUnit() {
        assertEquals("15 minutes before", reminderLabel(15, false))
        assertEquals("1 hour before", reminderLabel(60, false))
        assertEquals("2 days before", reminderLabel(2880, false))
        assertEquals("1 week before", reminderLabel(10080, false))
        assertEquals("90 minutes before", reminderLabel(90, false))
        assertEquals("At the start", reminderLabel(0, false))
        assertEquals("The day before at 09:00", reminderLabel(DAY_BEFORE_MORNING, true))
    }

    @Test
    fun onlyHttpsAddressesAreTaken() {
        assertEquals("https://mail.example.org/dav/", calendarAddress(" mail.example.org/dav/ "))
        assertEquals("https://mail.example.org:8443/x", calendarAddress("https://mail.example.org:8443/x"))
        assertEquals(null, calendarAddress("http://mail.example.org"))
        assertEquals(null, calendarAddress("https://"))
        assertEquals(null, calendarAddress("https://user:secret@example.org/"))
        assertEquals(null, calendarAddress("not an address"))
    }
}
