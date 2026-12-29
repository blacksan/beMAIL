package com.bemail.feature.calendar

import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.time.temporal.TemporalAdjusters
import java.util.Locale

fun weekStart(day: LocalDate, first: DayOfWeek): LocalDate = day.with(TemporalAdjusters.previousOrSame(first))

/** The whole weeks that show [month]: from the week of its first day to the week of its last. */
fun monthGrid(month: YearMonth, first: DayOfWeek): List<LocalDate> {
    val from = weekStart(month.atDay(1), first)
    val to = weekStart(month.atEndOfMonth(), first).plusDays(6)
    return List(ChronoUnit.DAYS.between(from, to).toInt() + 1) { from.plusDays(it.toLong()) }
}

/** The page numbers of the month and week pagers. */
object Pages {
    private const val FIRST_YEAR = 1900
    const val MONTHS = 201 * 12
    const val WEEKS = MONTHS * 5

    fun ofMonth(month: YearMonth): Int = ((month.year - FIRST_YEAR) * 12 + month.monthValue - 1).coerceIn(0, MONTHS - 1)

    fun month(page: Int): YearMonth = YearMonth.of(FIRST_YEAR + page / 12, page % 12 + 1)

    private fun anchor(first: DayOfWeek) = weekStart(LocalDate.of(FIRST_YEAR, 1, 1), first)

    fun ofWeek(day: LocalDate, first: DayOfWeek): Int =
        ChronoUnit.WEEKS.between(anchor(first), weekStart(day, first)).toInt().coerceIn(0, WEEKS - 1)

    fun week(page: Int, first: DayOfWeek): LocalDate = anchor(first).plusWeeks(page.toLong())
}

private fun format(pattern: String) = DateTimeFormatter.ofPattern(pattern, Locale.getDefault())

/** 24-hour, as the rest of the app. */
fun timeText(at: ZonedDateTime): String = format("HH:mm").format(at)

fun timeText(minuteOfDay: Int): String = String.format(Locale.US, "%02d:%02d", minuteOfDay / 60, minuteOfDay % 60)

fun monthTitle(day: LocalDate): String = format("MMMM yyyy").format(day)

fun chosenSubtitle(day: LocalDate): String = format("EEEE d").format(day)

/** "Tuesday 29 December", with the year when it is not this one. */
fun longDay(day: LocalDate, today: LocalDate): String =
    format(if (day.year == today.year) "EEEE d MMMM" else "EEEE d MMMM yyyy").format(day)

fun fullDate(day: LocalDate): String = format("d MMMM yyyy").format(day)

fun shortDate(day: LocalDate, today: LocalDate): String =
    format(if (day.year == today.year) "EEE d MMM" else "d MMM yyyy").format(day)

fun dayHeading(day: LocalDate, today: LocalDate): String {
    val short = format(if (day.year == today.year) "d MMMM" else "d MMMM yyyy").format(day)
    return when (day) {
        today -> "Today, $short"
        today.plusDays(1) -> "Tomorrow, $short"
        today.minusDays(1) -> "Yesterday, $short"
        else -> longDay(day, today)
    }
}

fun monthTitle(month: YearMonth): String = monthTitle(month.atDay(1))

/** When a whole event is, in one or two lines. */
fun whenText(allDay: Boolean, start: ZonedDateTime, end: ZonedDateTime, first: LocalDate, last: LocalDate, today: LocalDate): Pair<String, String> = when {
    allDay && first == last -> longDay(first, today) to "All day"
    allDay -> longDay(first, today) to "to ${longDay(last, today)}"
    start.toLocalDate() == end.toLocalDate() -> longDay(start.toLocalDate(), today) to "${timeText(start)} to ${timeText(end)}"
    else -> "${longDay(start.toLocalDate(), today)}, ${timeText(start)}" to
        "to ${longDay(end.toLocalDate(), today)}, ${timeText(end)}"
}

/** "Wed 6 Jan, 08:30", for a line about one event. */
fun briefTime(day: LocalDate, minuteOfDay: Int?, today: LocalDate): String =
    shortDate(day, today) + (minuteOfDay?.let { ", " + timeText(it) } ?: "")

fun zoned(seconds: java.time.Instant, zone: ZoneId): ZonedDateTime = seconds.atZone(zone)

private const val HOUR = 60
private const val DAY = 24 * HOUR
private const val WEEK = 7 * DAY

/** 900 minutes before midnight: nine in the morning of the day before an all-day event. */
const val DAY_BEFORE_MORNING = DAY - 9 * HOUR

fun reminderLabel(minutes: Int, allDay: Boolean): String {
    fun count(n: Int, unit: String) = "$n $unit${if (n == 1) "" else "s"} before"
    return when {
        allDay && minutes == DAY_BEFORE_MORNING -> "The day before at 09:00"
        minutes == 0 -> if (allDay) "On the day" else "At the start"
        minutes % WEEK == 0 -> count(minutes / WEEK, "week")
        minutes % DAY == 0 -> count(minutes / DAY, "day")
        minutes % HOUR == 0 -> count(minutes / HOUR, "hour")
        else -> count(minutes, "minute")
    }
}
