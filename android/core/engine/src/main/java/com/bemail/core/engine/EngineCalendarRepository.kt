package com.bemail.core.engine

import com.bemail.core.data.CalendarRepository
import com.bemail.core.model.CalendarConflict
import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.CalendarStatus
import com.bemail.core.model.EditScope
import com.bemail.core.model.EventDetail
import com.bemail.core.model.EventDraft
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import com.bemail.core.model.Occurrence
import com.bemail.core.model.Reminder
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.flow.Flow

private fun account(id: String): Long = id.toLongOrNull() ?: throw MailFailure(FailureKind.GONE, "That account no longer exists")

/** The calendar, through the engine. Days are turned into instants here, in the zone the caller shows them in. */
class EngineCalendarRepository(private val engine: MailEngine) : CalendarRepository {
    override fun observeChanges(): Flow<Unit> = engine.calendarChanges()

    override suspend fun calendars(): List<CalendarInfo> = engine.call { calendars() }.map { it.toModel() }

    override suspend fun status(accountId: String): CalendarStatus = engine.call { calendarState(account(accountId)) }.toModel()

    override suspend fun address(accountId: String): String? = engine.call { calendarUrl(account(accountId)) }

    override suspend fun occurrences(from: LocalDate, until: LocalDate, zone: ZoneId): List<Occurrence> {
        // The start of a day is not always midnight: some zones skip it when the clocks change.
        val start = from.atStartOfDay(zone).toEpochSecond()
        val end = until.atStartOfDay(zone).toEpochSecond()
        return engine.call { occurrences(start, end, zone.id) }.map { it.toModel() }
    }

    override suspend fun event(eventId: Long, occurrence: Long, zone: ZoneId): EventDetail? = try {
        engine.call { eventDetail(eventId, occurrence, zone.id) }.toModel()
    } catch (e: MailFailure) {
        if (e.kind == FailureKind.GONE) null else throw e
    }

    override suspend fun save(draft: EventDraft, scope: EditScope): Long = engine.call { saveEvent(draft.toFfi(), scope.toFfi()) }

    override suspend fun delete(eventId: Long, occurrence: Long, scope: EditScope) =
        engine.call { deleteEvent(eventId, occurrence, scope.toFfi()) }

    override suspend fun deleteAll(eventIds: List<Long>) = engine.call { deleteEvents(eventIds) }

    override suspend fun reminders(from: Instant, to: Instant, zone: ZoneId): List<Reminder> =
        engine.call { reminders(from.epochSecond, to.epochSecond, zone.id) }.map { it.toModel() }

    override suspend fun conflicts(): List<CalendarConflict> = engine.call { calendarConflicts() }.map { it.toModel() }

    override suspend fun dismissConflict(id: Long) = engine.call { dismissCalendarConflict(id) }

    override suspend fun refresh(timeoutMillis: Long): Boolean = engine.call { refreshCalendars(timeoutMillis.toULong()) }

    override suspend fun setShown(calendarId: Long, shown: Boolean) = engine.call { setCalendarShown(calendarId, shown) }

    override suspend fun setDefault(calendarId: Long) = engine.call { setDefaultCalendar(calendarId) }

    override suspend fun setEnabled(accountId: String, enabled: Boolean) =
        engine.call { setCalendarEnabled(account(accountId), enabled) }

    override suspend fun setAddress(accountId: String, url: String?) = engine.call { setCalendarUrl(account(accountId), url) }
}
