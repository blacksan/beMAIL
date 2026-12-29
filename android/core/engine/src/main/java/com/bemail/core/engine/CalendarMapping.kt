package com.bemail.core.engine

import com.bemail.core.engine.ffi.Answer as FfiAnswer
import com.bemail.core.engine.ffi.CalendarConflict as FfiConflict
import com.bemail.core.engine.ffi.CalendarDate
import com.bemail.core.engine.ffi.CalendarInfo as FfiCalendarInfo
import com.bemail.core.engine.ffi.CalendarState
import com.bemail.core.engine.ffi.EditScope as FfiScope
import com.bemail.core.engine.ffi.EventDetail as FfiDetail
import com.bemail.core.engine.ffi.EventDraft as FfiDraft
import com.bemail.core.engine.ffi.EventTime as FfiTime
import com.bemail.core.engine.ffi.Occurrence as FfiOccurrence
import com.bemail.core.engine.ffi.Reminder as FfiReminder
import com.bemail.core.engine.ffi.Repeat as FfiRepeat
import com.bemail.core.engine.ffi.RepeatKind as FfiRepeatKind
import com.bemail.core.model.Address
import com.bemail.core.model.Answer
import com.bemail.core.model.Attendee
import com.bemail.core.model.CalendarConflict
import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.CalendarStatus
import com.bemail.core.model.EditScope
import com.bemail.core.model.EventDetail
import com.bemail.core.model.EventDraft
import com.bemail.core.model.EventTime
import com.bemail.core.model.Occurrence
import com.bemail.core.model.Reminder
import com.bemail.core.model.Repeat
import com.bemail.core.model.RepeatKind
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate

// The one place where the engine's seconds since 1970, plain dates and numbered weekdays become java.time.

internal fun CalendarDate.toModel(): LocalDate = LocalDate.of(year, month.toInt(), day.toInt())

internal fun LocalDate.toFfi() = CalendarDate(year, monthValue.toUInt(), dayOfMonth.toUInt())

private fun instant(seconds: Long): Instant = Instant.ofEpochSecond(seconds)

internal fun FfiCalendarInfo.toModel() = CalendarInfo(
    id = id,
    accountId = account.toString(),
    name = name,
    colour = 0xFF000000L or colour.toLong(),
    writable = writable,
    shown = shown,
    isDefault = default,
)

internal fun CalendarState.toModel(): CalendarStatus = when (this) {
    is CalendarState.Off -> CalendarStatus.Off
    is CalendarState.New -> CalendarStatus.New
    is CalendarState.NotFound -> CalendarStatus.NotFound
    is CalendarState.UpToDate -> CalendarStatus.UpToDate(instant(at))
    is CalendarState.Offline -> CalendarStatus.Offline(instant(since))
    is CalendarState.NeedsPassword -> CalendarStatus.NeedsPassword
    is CalendarState.Failed -> CalendarStatus.Failed(text)
}

internal fun FfiOccurrence.toModel() = Occurrence(
    eventId = event,
    occurrence = occurrence,
    calendarId = calendar,
    start = instant(start),
    end = instant(end),
    firstDay = firstDay.toModel(),
    lastDay = lastDay.toModel(),
    allDay = allDay,
    title = title,
    location = location,
    repeating = repeating,
    cancelled = cancelled,
    tentative = tentative,
    pending = pending,
)

internal fun FfiRepeatKind.toModel() = when (this) {
    FfiRepeatKind.NEVER -> RepeatKind.NEVER
    FfiRepeatKind.DAILY -> RepeatKind.DAILY
    FfiRepeatKind.WEEKLY -> RepeatKind.WEEKLY
    FfiRepeatKind.MONTHLY -> RepeatKind.MONTHLY
    FfiRepeatKind.YEARLY -> RepeatKind.YEARLY
    FfiRepeatKind.CUSTOM -> RepeatKind.CUSTOM
}

internal fun RepeatKind.toFfi() = when (this) {
    RepeatKind.NEVER -> FfiRepeatKind.NEVER
    RepeatKind.DAILY -> FfiRepeatKind.DAILY
    RepeatKind.WEEKLY -> FfiRepeatKind.WEEKLY
    RepeatKind.MONTHLY -> FfiRepeatKind.MONTHLY
    RepeatKind.YEARLY -> FfiRepeatKind.YEARLY
    RepeatKind.CUSTOM -> FfiRepeatKind.CUSTOM
}

/** The engine numbers weekdays 1 (Monday) to 7, as [DayOfWeek] does. */
internal fun FfiRepeat.toModel() = Repeat(
    kind = kind.toModel(),
    interval = interval.toInt().coerceAtLeast(1),
    weekdays = weekdays.map { it.toInt() }.filter { it in 1..7 }.map { DayOfWeek.of(it) }.toSet(),
    until = until?.toModel(),
)

internal fun Repeat.toFfi() = FfiRepeat(
    kind = kind.toFfi(),
    // The engine compares with what it gave: an event that does not repeat has none.
    interval = if (kind == RepeatKind.NEVER) 0u else interval.coerceAtLeast(1).toUInt(),
    weekdays = weekdays.sorted().map { it.value.toUInt() },
    until = until?.toFfi(),
)

internal fun FfiTime.toModel(): EventTime = when (this) {
    is FfiTime.Timed -> EventTime.Timed(instant(start), instant(end), zone)
    is FfiTime.AllDay -> EventTime.AllDay(first.toModel(), last.toModel())
}

internal fun EventTime.toFfi(): FfiTime = when (this) {
    is EventTime.Timed -> FfiTime.Timed(start.epochSecond, end.epochSecond, zone)
    is EventTime.AllDay -> FfiTime.AllDay(first.toFfi(), last.toFfi())
}

internal fun FfiDraft.toModel() = EventDraft(
    eventId = event,
    occurrence = occurrence,
    calendarId = calendar,
    title = title,
    location = location,
    notes = notes,
    time = time.toModel(),
    repeat = repeat.toModel(),
    reminders = reminders.map { it.toInt() },
)

internal fun EventDraft.toFfi() = FfiDraft(
    event = eventId,
    occurrence = occurrence,
    calendar = calendarId,
    title = title,
    location = location,
    notes = notes,
    time = time.toFfi(),
    repeat = repeat.toFfi(),
    reminders = reminders.map { it.toUInt() },
)

internal fun EditScope.toFfi() = if (this == EditScope.THIS) FfiScope.THIS else FfiScope.ALL

private fun FfiAnswer.toModel() = when (this) {
    FfiAnswer.NEEDS_ACTION -> Answer.NEEDS_ACTION
    FfiAnswer.ACCEPTED -> Answer.ACCEPTED
    FfiAnswer.DECLINED -> Answer.DECLINED
    FfiAnswer.TENTATIVE -> Answer.TENTATIVE
    FfiAnswer.OTHER -> Answer.OTHER
}

private fun person(name: String, email: String) = Address(name.ifBlank { email }, email)

internal fun FfiDetail.toModel() = EventDetail(
    row = row.toModel(),
    draft = draft.toModel(),
    organiser = organiser?.let { person(it.name, it.email) },
    attendees = attendees.map { Attendee(it.person.name.ifBlank { it.person.email }, it.person.email, it.answer.toModel()) },
    repeatText = repeatText,
    editable = editable,
    deletable = deletable,
    readOnlyReason = readOnlyReason,
    invitation = invitation,
    notifiesOthers = notifiesOthers,
    related = related,
)

internal fun FfiReminder.toModel() = Reminder(
    at = instant(at),
    eventId = event,
    occurrence = occurrence,
    calendarId = calendar,
    title = title,
    location = location,
    start = instant(start),
    allDay = allDay,
)

internal fun FfiConflict.toModel() = CalendarConflict(
    id = id,
    accountId = account.toString(),
    eventId = event,
    title = title,
    text = text,
    mine = mine?.toModel(),
)
