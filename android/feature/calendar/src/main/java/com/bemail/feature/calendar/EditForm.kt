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
import java.time.temporal.ChronoUnit
import kotlinx.serialization.Serializable

private const val MINUTES_PER_DAY = 24 * 60

/**
 * What the editor holds: dates and times as the user sees them in [zone]. Days are ISO dates and times minutes after
 * midnight, so that the whole form can be saved across process death.
 */
@Serializable
data class EditForm(
    val title: String = "",
    val location: String = "",
    val notes: String = "",
    val allDay: Boolean = false,
    val startDay: String,
    val startMinute: Int,
    val endDay: String,
    val endMinute: Int,
    /** The stored instants, kept while the fields are untouched: a clock change can make a time ambiguous. */
    val keptStart: Long? = null,
    val keptEnd: Long? = null,
    /** The zone the fields are in: the phone's. */
    val zone: String,
    /** The zone the event is kept in. */
    val eventZone: String,
    val kind: RepeatKind = RepeatKind.NEVER,
    val interval: Int = 1,
    val weekdays: List<Int> = emptyList(),
    val until: String? = null,
    val reminders: List<Int> = emptyList(),
    val calendarId: Long = 0,
) {
    val start: LocalDateTime get() = at(startDay, startMinute)
    val end: LocalDateTime get() = at(endDay, endMinute)
    val startDate: LocalDate get() = LocalDate.parse(startDay)
    val endDate: LocalDate get() = LocalDate.parse(endDay)
    val untilDate: LocalDate? get() = until?.let(LocalDate::parse)

    private fun at(day: String, minute: Int) = LocalDate.parse(day).atStartOfDay().plusMinutes(minute.toLong())

    /** The days a weekly repeat is on: the day it starts on unless others were chosen. */
    val repeatDays: Set<DayOfWeek>
        get() = weekdays.map { DayOfWeek.of(it) }.toSet().ifEmpty { setOf(startDate.dayOfWeek) }

    /** Moving the start keeps the length. */
    fun withStart(day: LocalDate = startDate, minute: Int = startMinute): EditForm {
        val newStart = day.atStartOfDay().plusMinutes(minute.toLong())
        val days = ChronoUnit.DAYS.between(startDate, endDate).coerceAtLeast(0)
        val length = ChronoUnit.MINUTES.between(start, end).coerceAtLeast(0)
        val newEnd = if (allDay) day.plusDays(days).atStartOfDay().plusMinutes(endMinute.toLong()) else newStart.plusMinutes(length)
        // A weekly repeat on the start's own weekday moves with it.
        val moved = if (weekdays == listOf(startDate.dayOfWeek.value)) listOf(day.dayOfWeek.value) else weekdays
        return copy(
            startDay = day.toString(),
            startMinute = minute,
            endDay = newEnd.toLocalDate().toString(),
            endMinute = minuteOf(newEnd),
            keptStart = null,
            keptEnd = null,
            weekdays = moved,
            until = untilDate?.let { maxOf(it, day).toString() },
        )
    }

    /** The end never comes before the start. */
    fun withEnd(day: LocalDate = endDate, minute: Int = endMinute): EditForm {
        var newDay = day
        var newMinute = minute
        if (allDay) {
            if (day < startDate) newDay = startDate
        } else if (day.atStartOfDay().plusMinutes(minute.toLong()) < start) {
            newDay = startDate
            newMinute = startMinute
        }
        return copy(endDay = newDay.toString(), endMinute = newMinute, keptStart = keptStart, keptEnd = null)
    }

    fun withAllDay(on: Boolean): EditForm {
        if (on == allDay) return this
        val kept = copy(allDay = on, keptStart = null, keptEnd = null, reminders = emptyList())
        return if (!on && kept.end < kept.start) kept.copy(endDay = startDay, endMinute = (startMinute + 60).coerceAtMost(MINUTES_PER_DAY - 1)) else kept
    }

    fun withKind(value: RepeatKind): EditForm =
        if (value == kind) this else copy(kind = value, interval = 1, weekdays = emptyList(), until = until.takeIf { value != RepeatKind.NEVER })

    fun toggleWeekday(day: DayOfWeek): EditForm {
        val now = repeatDays
        val next = if (day in now) now - day else now + day
        return if (next.isEmpty()) this else copy(weekdays = next.map { it.value }.sorted())
    }

    fun toggleReminder(minutes: Int): EditForm =
        copy(reminders = if (minutes in reminders) reminders - minutes else (reminders + minutes).sorted())

    fun time(): EventTime {
        if (allDay) return EventTime.AllDay(startDate, maxOf(startDate, endDate))
        val zone = ZoneId.of(zone)
        val from = keptStart?.let(Instant::ofEpochSecond) ?: start.atZone(zone).toInstant()
        val to = keptEnd?.let(Instant::ofEpochSecond) ?: end.atZone(zone).toInstant()
        return EventTime.Timed(from, maxOf(from, to), eventZone)
    }

    fun toDraft(eventId: Long?, occurrence: Long) = EventDraft(
        eventId = eventId,
        occurrence = occurrence,
        calendarId = calendarId,
        title = title.trim(),
        location = location.trim(),
        notes = notes,
        time = time(),
        repeat = Repeat(
            kind = kind,
            interval = interval,
            weekdays = if (kind == RepeatKind.WEEKLY || kind == RepeatKind.CUSTOM) weekdays.map { DayOfWeek.of(it) }.toSet() else emptySet(),
            until = untilDate.takeIf { kind != RepeatKind.NEVER },
        ),
        reminders = reminders,
    )

    companion object {
        private fun minuteOf(time: LocalDateTime) = time.hour * 60 + time.minute

        /** A new event on [day] at the next full hour, an hour long. */
        fun new(day: LocalDate, now: LocalDateTime, zone: ZoneId, calendarId: Long): EditForm {
            val start = day.atTime((now.hour + 1).coerceAtMost(23), 0)
            val end = start.plusHours(1)
            return EditForm(
                startDay = start.toLocalDate().toString(),
                startMinute = minuteOf(start),
                endDay = end.toLocalDate().toString(),
                endMinute = minuteOf(end),
                zone = zone.id,
                eventZone = zone.id,
                reminders = listOf(15),
                calendarId = calendarId,
            )
        }

        fun of(draft: EventDraft, zone: ZoneId): EditForm {
            val base = EditForm(
                title = draft.title,
                location = draft.location,
                notes = draft.notes,
                startDay = "1970-01-01",
                startMinute = 9 * 60,
                endDay = "1970-01-01",
                endMinute = 10 * 60,
                zone = zone.id,
                eventZone = zone.id,
                kind = draft.repeat.kind,
                interval = draft.repeat.interval,
                weekdays = draft.repeat.weekdays.map { it.value }.sorted(),
                until = draft.repeat.until?.toString(),
                reminders = draft.reminders.sorted(),
                calendarId = draft.calendarId,
            )
            return when (val time = draft.time) {
                is EventTime.AllDay -> base.copy(allDay = true, startDay = time.first.toString(), endDay = time.last.toString())
                is EventTime.Timed -> {
                    val from = time.start.atZone(zone).toLocalDateTime()
                    val to = time.end.atZone(zone).toLocalDateTime()
                    base.copy(
                        startDay = from.toLocalDate().toString(),
                        startMinute = minuteOf(from),
                        endDay = to.toLocalDate().toString(),
                        endMinute = minuteOf(to),
                        keptStart = time.start.epochSecond,
                        keptEnd = time.end.epochSecond,
                        eventZone = time.zone,
                    )
                }
            }
        }
    }
}
