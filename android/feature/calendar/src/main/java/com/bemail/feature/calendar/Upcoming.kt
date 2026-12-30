package com.bemail.feature.calendar

import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.Occurrence
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.temporal.ChronoUnit

private val link = Regex("https?://([^/\\s?#:]+)\\S*", RegexOption.IGNORE_CASE)

private fun Occurrence.isOver(now: Instant) = end <= now && !(end == start && start == now)

/**
 * What is still to come, for the home screen: the days from today to before [until] that have events, without those that
 * are over or cancelled, and at most [most] rows.
 */
fun upcoming(
    occurrences: List<Occurrence>,
    calendars: List<CalendarInfo>,
    now: Instant,
    zone: ZoneId,
    until: LocalDate,
    most: Int,
): List<AgendaDay> {
    val today = now.atZone(zone).toLocalDate()
    val known = calendars.associateBy { it.id }
    val byDay = sortedMapOf<LocalDate, MutableList<Occurrence>>()
    occurrences.filterNot { it.cancelled || it.isOver(now) }.forEach { o ->
        daysOf(o, today, until).forEach { byDay.getOrPut(it) { mutableListOf() } += o }
    }
    var room = most
    return byDay.mapNotNull { (day, events) ->
        val rows = events.sortedWith(dayOrder(day)).take(room).map { o ->
            val row = agendaRow(o, day, zone, known[o.calendarId])
            // A meeting's address is long and says little: its server is enough.
            row.copy(subtitle = row.subtitle.replace(link) { it.groupValues[1] })
        }
        room -= rows.size
        rows.takeIf { it.isNotEmpty() }?.let { AgendaDay(day, it) }
    }
}

/** When [upcoming] will next look different by itself: an event ends today, or a new day begins. */
fun nextTurn(occurrences: List<Occurrence>, now: Instant, zone: ZoneId): Instant {
    val midnight = now.atZone(zone).toLocalDate().plusDays(1).atStartOfDay(zone).toInstant()
    val end = occurrences.filterNot { it.cancelled }.map { it.end }.filter { it > now && it < midnight }.minOrNull()
    // Never at once again: alarms in the past or the same second would go round.
    return maxOf(end ?: midnight, now.plusSeconds(1)).truncatedTo(ChronoUnit.SECONDS).plusSeconds(1)
}
