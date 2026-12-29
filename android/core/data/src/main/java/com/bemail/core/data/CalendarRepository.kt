package com.bemail.core.data

import com.bemail.core.model.CalendarConflict
import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.CalendarStatus
import com.bemail.core.model.EditScope
import com.bemail.core.model.EventDetail
import com.bemail.core.model.EventDraft
import com.bemail.core.model.Occurrence
import com.bemail.core.model.Reminder
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.flow.Flow

/**
 * The seam between the UI and the calendar. Calls suspend and throw [com.bemail.core.model.MailFailure].
 * Changes are saved on the phone at once and reach the server in the background.
 */
interface CalendarRepository {
    /** Emits at once, then whenever calendars, events, their states or conflicts change. */
    fun observeChanges(): Flow<Unit>

    suspend fun calendars(): List<CalendarInfo>
    suspend fun status(accountId: String): CalendarStatus

    /** The calendar address given by hand, if any. */
    suspend fun address(accountId: String): String?

    /** Occurrences in shown calendars that touch the days from [from] up to, not including, [until]. */
    suspend fun occurrences(from: LocalDate, until: LocalDate, zone: ZoneId): List<Occurrence>

    /** Null if it no longer exists. */
    suspend fun event(eventId: Long, occurrence: Long, zone: ZoneId): EventDetail?

    /** Returns the event's id. */
    suspend fun save(draft: EventDraft, scope: EditScope): Long
    suspend fun delete(eventId: Long, occurrence: Long, scope: EditScope)

    /** Deletes several events whole. */
    suspend fun deleteAll(eventIds: List<Long>)

    suspend fun reminders(from: Instant, to: Instant, zone: ZoneId): List<Reminder>

    suspend fun conflicts(): List<CalendarConflict>
    suspend fun dismissConflict(id: Long)

    /** Syncs with the servers, waiting up to [timeoutMillis]; false if time ran out. */
    suspend fun refresh(timeoutMillis: Long): Boolean

    suspend fun setShown(calendarId: Long, shown: Boolean)
    suspend fun setDefault(calendarId: Long)
    suspend fun setEnabled(accountId: String, enabled: Boolean)

    /** An https address to use instead of looking for one; null to look again. */
    suspend fun setAddress(accountId: String, url: String?)
}
