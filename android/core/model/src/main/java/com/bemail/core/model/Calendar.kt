package com.bemail.core.model

import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate

/** One calendar of an account. [colour] is ARGB. */
data class CalendarInfo(
    val id: Long,
    val accountId: String,
    val name: String,
    val colour: Long,
    val writable: Boolean = true,
    val shown: Boolean = true,
    /** Where new events go unless another is chosen. At most one. */
    val isDefault: Boolean = false,
)

/** How an account's calendar is doing. */
sealed interface CalendarStatus {
    /** Turned off, or a POP3 account without a calendar address. */
    data object Off : CalendarStatus

    /** Not looked for yet. */
    data object New : CalendarStatus

    /** The server has no calendar. */
    data object NotFound : CalendarStatus
    data class UpToDate(val at: Instant) : CalendarStatus
    data class Offline(val since: Instant) : CalendarStatus
    data object NeedsPassword : CalendarStatus
    data class Failed(val text: String) : CalendarStatus
}

/** One row of an agenda. */
data class Occurrence(
    val eventId: Long,
    /** Which occurrence of a series this is: handed back as it is. */
    val occurrence: Long,
    val calendarId: Long,
    val start: Instant,
    /** Exclusive. */
    val end: Instant,
    /** The first and last day it touches, in the zone asked for. */
    val firstDay: LocalDate,
    val lastDay: LocalDate,
    val allDay: Boolean,
    val title: String,
    val location: String = "",
    val repeating: Boolean = false,
    val cancelled: Boolean = false,
    val tentative: Boolean = false,
    /** Changed here and not yet on the server. */
    val pending: Boolean = false,
)

enum class RepeatKind {
    NEVER, DAILY, WEEKLY, MONTHLY, YEARLY,

    /** A rule the editor cannot express. Saving it unchanged keeps the rule. */
    CUSTOM,
}

data class Repeat(
    val kind: RepeatKind = RepeatKind.NEVER,
    /** Every how many days, weeks, months or years; 0 counts as 1. */
    val interval: Int = 1,
    /** Weekly only; empty means the day it starts on. */
    val weekdays: Set<DayOfWeek> = emptySet(),
    /** The last day it may occur on. */
    val until: LocalDate? = null,
)

sealed interface EventTime {
    /** [zone] is the IANA zone the event is kept in. */
    data class Timed(val start: Instant, val end: Instant, val zone: String) : EventTime

    /** Both days inclusive. */
    data class AllDay(val first: LocalDate, val last: LocalDate) : EventTime
}

/** What the editor saves. */
data class EventDraft(
    /** Null for a new event. */
    val eventId: Long?,
    /** The [Occurrence.occurrence] being edited; 0 for a new event. */
    val occurrence: Long,
    val calendarId: Long,
    val title: String,
    val location: String,
    val notes: String,
    val time: EventTime,
    val repeat: Repeat = Repeat(),
    /** Minutes before the start. */
    val reminders: List<Int> = emptyList(),
)

/** How much of a repeating event a change applies to. */
enum class EditScope { THIS, ALL }

enum class Answer { NEEDS_ACTION, ACCEPTED, DECLINED, TENTATIVE, OTHER }

data class Attendee(val name: String, val email: String, val answer: Answer)

data class EventDetail(
    val row: Occurrence,
    val draft: EventDraft,
    val organiser: Address? = null,
    val attendees: List<Attendee> = emptyList(),
    /** The repeat rule in words; empty if it does not. */
    val repeatText: String = "",
    val editable: Boolean = true,
    val deletable: Boolean = true,
    val readOnlyReason: String = "",
    /** Organised by somebody else. */
    val invitation: Boolean = false,
    /** Saving or deleting makes the server send mail to other people. */
    val notifiesOthers: Boolean = false,
    /** For an invitation: other coming meetings with the same name and organiser, perhaps parts of one series. */
    val related: List<Long> = emptyList(),
)

/** Something for the phone to ring. */
data class Reminder(
    val at: Instant,
    val eventId: Long,
    val occurrence: Long,
    val calendarId: Long,
    val title: String,
    val location: String,
    val start: Instant,
    val allDay: Boolean,
)

/** A change made here that the server did not take because the event had changed there. */
data class CalendarConflict(
    val id: Long,
    val accountId: String,
    /** Null if the event is gone from the server. */
    val eventId: Long?,
    val title: String,
    val text: String,
    /** What the user had; null if it was a deletion. */
    val mine: EventDraft?,
)
