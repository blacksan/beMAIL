package com.bemail.core.testing

import com.bemail.core.data.CalendarRepository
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
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update

const val SAMPLE_WORK_CALENDAR = 1L
const val SAMPLE_TEAM_CALENDAR = 2L
const val SAMPLE_TRAVEL_CALENDAR = 3L

/** An event of the sample; [repeatText] is set for one that repeats. */
data class SampleEvent(
    val draft: EventDraft,
    val repeatText: String = "",
    val attendees: List<Attendee> = emptyList(),
    val organiser: Address? = null,
    val cancelled: Boolean = false,
    val tentative: Boolean = false,
    val pending: Boolean = false,
    val readOnlyReason: String = "",
    val notifiesOthers: Boolean = false,
    val related: List<Long> = emptyList(),
)

/**
 * A calendar with fixed events around [today]. A repeating event shows only its first time: the rules are the engine's
 * business. What was saved and deleted is recorded.
 */
class SampleCalendarRepository(
    val today: LocalDate,
    private val zone: ZoneId,
    events: List<SampleEvent> = sampleEvents(today, zone),
    calendars: List<CalendarInfo> = sampleCalendars(),
) : CalendarRepository {
    val events = events.associateBy { it.draft.eventId!! }.toMutableMap()
    val calendarList = calendars.toMutableList()
    val statuses = mutableMapOf<String, CalendarStatus>()
    var otherStatus: CalendarStatus = CalendarStatus.NotFound
    val addresses = mutableMapOf<String, String>()
    val conflictList = mutableListOf<CalendarConflict>()
    val saved = mutableListOf<Pair<EventDraft, EditScope>>()
    val deleted = mutableListOf<Triple<Long, Long, EditScope>>()
    var refreshes = 0
    private val revision = MutableStateFlow(0L)

    fun changed() = revision.update { it + 1 }

    override fun observeChanges(): Flow<Unit> = revision.map { }

    override suspend fun calendars(): List<CalendarInfo> = calendarList.toList()

    override suspend fun status(accountId: String): CalendarStatus = statuses[accountId]
        ?: if (calendarList.any { it.accountId == accountId }) CalendarStatus.UpToDate(Instant.EPOCH) else otherStatus

    override suspend fun address(accountId: String): String? = addresses[accountId]

    private fun row(event: SampleEvent): Occurrence {
        val d = event.draft
        val start: Instant
        val end: Instant
        val first: LocalDate
        val last: LocalDate
        when (val time = d.time) {
            is EventTime.Timed -> {
                start = time.start
                end = time.end
                first = start.atZone(zone).toLocalDate()
                last = maxOf(first, end.minusSeconds(1).atZone(zone).toLocalDate())
            }
            is EventTime.AllDay -> {
                first = time.first
                last = time.last
                start = first.atStartOfDay(zone).toInstant()
                end = last.plusDays(1).atStartOfDay(zone).toInstant()
            }
        }
        return Occurrence(
            eventId = d.eventId!!,
            occurrence = start.epochSecond,
            calendarId = d.calendarId,
            start = start,
            end = end,
            firstDay = first,
            lastDay = last,
            allDay = d.time is EventTime.AllDay,
            title = d.title,
            location = d.location,
            repeating = d.repeat.kind != RepeatKind.NEVER,
            cancelled = event.cancelled,
            tentative = event.tentative,
            pending = event.pending,
        )
    }

    override suspend fun occurrences(from: LocalDate, until: LocalDate, zone: ZoneId): List<Occurrence> {
        val shown = calendarList.filter { it.shown }.map { it.id }.toSet()
        return events.values.map(::row)
            .filter { it.calendarId in shown && it.firstDay < until && it.lastDay >= from }
            .sortedBy { it.start }
    }

    override suspend fun event(eventId: Long, occurrence: Long, zone: ZoneId): EventDetail? {
        val event = events[eventId] ?: return null
        val row = row(event)
        val editable = event.readOnlyReason.isEmpty()
        return EventDetail(
            row = row,
            draft = event.draft.copy(occurrence = occurrence),
            organiser = event.organiser,
            attendees = event.attendees,
            repeatText = event.repeatText,
            editable = editable,
            deletable = editable,
            readOnlyReason = event.readOnlyReason,
            notifiesOthers = event.notifiesOthers,
            related = event.related,
        )
    }

    override suspend fun save(draft: EventDraft, scope: EditScope): Long {
        saved += draft to scope
        val id = draft.eventId ?: ((events.keys.maxOrNull() ?: 0L) + 1)
        events[id] = events[id]?.copy(draft = draft.copy(eventId = id), pending = true)
            ?: SampleEvent(draft.copy(eventId = id), pending = true)
        changed()
        return id
    }

    override suspend fun delete(eventId: Long, occurrence: Long, scope: EditScope) {
        deleted += Triple(eventId, occurrence, scope)
        events.remove(eventId)
        changed()
    }

    override suspend fun deleteAll(eventIds: List<Long>) = eventIds.forEach { delete(it, 0, EditScope.ALL) }

    override suspend fun reminders(from: Instant, to: Instant, zone: ZoneId): List<Reminder> =
        events.values.flatMap { event ->
            val row = row(event)
            event.draft.reminders.map { minutes ->
                Reminder(
                    row.start.minusSeconds(60L * minutes), row.eventId, row.occurrence, row.calendarId, row.title,
                    row.location, row.start, row.allDay,
                )
            }
        }.filter { it.at >= from && it.at < to }.sortedBy { it.at }

    override suspend fun conflicts(): List<CalendarConflict> = conflictList.toList()

    override suspend fun dismissConflict(id: Long) {
        conflictList.removeAll { it.id == id }
        changed()
    }

    override suspend fun refresh(timeoutMillis: Long): Boolean {
        refreshes++
        return true
    }

    override suspend fun setShown(calendarId: Long, shown: Boolean) = update(calendarId) { it.copy(shown = shown) }

    override suspend fun setDefault(calendarId: Long) {
        calendarList.replaceAll { it.copy(isDefault = it.id == calendarId) }
        changed()
    }

    private fun update(id: Long, change: (CalendarInfo) -> CalendarInfo) {
        calendarList.replaceAll { if (it.id == id) change(it) else it }
        changed()
    }

    override suspend fun setEnabled(accountId: String, enabled: Boolean) {
        statuses[accountId] = if (enabled) CalendarStatus.New else CalendarStatus.Off
        changed()
    }

    override suspend fun setAddress(accountId: String, url: String?) {
        if (url == null) addresses.remove(accountId) else addresses[accountId] = url
        changed()
    }
}

fun sampleCalendars() = listOf(
    CalendarInfo(SAMPLE_WORK_CALENDAR, "work", "Calendar", 0xFF8FA2FF, isDefault = true),
    CalendarInfo(SAMPLE_TEAM_CALENDAR, "work", "Team calendar", 0xFF5BD69B),
    CalendarInfo(SAMPLE_TRAVEL_CALENDAR, "personal", "Trips", 0xFFF4B43A),
)

fun sampleEvents(today: LocalDate, zone: ZoneId): List<SampleEvent> {
    var id = 0L
    fun timed(
        day: LocalDate,
        from: String,
        to: String,
        title: String,
        place: String = "",
        calendar: Long = SAMPLE_WORK_CALENDAR,
        repeat: Repeat = Repeat(),
        reminders: List<Int> = emptyList(),
        notes: String = "",
    ) = EventDraft(
        ++id, 0, calendar, title, place, notes,
        EventTime.Timed(
            day.atTime(LocalTime.parse(from)).atZone(zone).toInstant(),
            day.atTime(LocalTime.parse(to)).atZone(zone).toInstant(),
            zone.id,
        ),
        repeat, reminders,
    )
    fun allDay(day: LocalDate, title: String, calendar: Long) =
        EventDraft(++id, 0, calendar, title, "", "", EventTime.AllDay(day, day))

    val list = mutableListOf(
        SampleEvent(
            timed(today, "09:00", "09:30", "Team stand-up", "Video call", repeat = Repeat(RepeatKind.DAILY)),
            repeatText = "Every day",
        ),
        SampleEvent(
            timed(
                today, "11:00", "12:30", "Rollout review", "Boardroom 2",
                repeat = Repeat(RepeatKind.WEEKLY, weekdays = setOf(today.dayOfWeek), until = today.plusMonths(6)),
                reminders = listOf(15),
                notes = "Agenda: https://example.org/agenda",
            ),
            repeatText = "Every week",
            attendees = listOf(
                Attendee("Daniel Mwangi", "daniel@example.org", Answer.ACCEPTED),
                Attendee("Leila Hassan", "leila@example.org", Answer.TENTATIVE),
                Attendee("Tomás Rivera", "tomas@example.org", Answer.NEEDS_ACTION),
            ),
            notifiesOthers = true,
        ),
        SampleEvent(allDay(today, "Aisha on leave", SAMPLE_TEAM_CALENDAR)),
        SampleEvent(timed(today.plusDays(1), "14:00", "15:00", "Budget planning", "Room 4")),
        SampleEvent(timed(today.plusDays(2), "10:00", "11:00", "Vendor call"), tentative = true),
    )
    // Something on other days of the month, for the dots of the grid.
    val start = today.withDayOfMonth(1)
    for ((day, calendars) in listOf(
        1 to listOf(SAMPLE_WORK_CALENDAR),
        3 to listOf(SAMPLE_WORK_CALENDAR, SAMPLE_TEAM_CALENDAR),
        8 to listOf(SAMPLE_WORK_CALENDAR),
        11 to listOf(SAMPLE_TRAVEL_CALENDAR),
        17 to listOf(SAMPLE_WORK_CALENDAR, SAMPLE_TEAM_CALENDAR),
        22 to listOf(SAMPLE_WORK_CALENDAR, SAMPLE_TRAVEL_CALENDAR),
        25 to listOf(SAMPLE_TEAM_CALENDAR),
    )) {
        val date = start.plusDays(day - 1L)
        if (date < today) calendars.forEach { list += SampleEvent(timed(date, "10:00", "11:00", "Site review", calendar = it)) }
    }
    return list
}
