package com.bemail.feature.calendar

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.CalendarRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.EditScope
import com.bemail.core.model.EventDetail
import com.bemail.core.model.MailFailure
import com.bemail.core.ui.reporting
import java.time.Clock
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.stateIn

data class EventUiState(
    val detail: EventDetail? = null,
    val calendarName: String = "",
    val account: String = "",
    val colour: Long = 0xFF808080,
    val zone: ZoneId,
    val today: LocalDate,
    /** Deleted, here or elsewhere: the page closes. */
    val gone: Boolean = false,
)

@OptIn(ExperimentalCoroutinesApi::class)
class EventViewModel(
    private val eventId: Long,
    private val occurrence: Long,
    private val repository: CalendarRepository,
    private val mail: MailRepository,
    private val clock: Clock,
    zone: StateFlow<ZoneId>,
    private val messenger: Messenger,
) : ViewModel() {
    private val deleted = MutableStateFlow(false)

    private fun today(zone: ZoneId) = clock.instant().atZone(zone).toLocalDate()

    private val loaded = combine(repository.observeChanges(), zone) { _, z -> z }.mapLatest { z ->
        try {
            val detail = repository.event(eventId, occurrence, z)
                ?: return@mapLatest EventUiState(zone = z, today = today(z), gone = true)
            val calendar = repository.calendars().firstOrNull { it.id == detail.row.calendarId }
            val account = mail.observeAccounts().first().firstOrNull { it.id == calendar?.accountId }
            EventUiState(
                detail, calendar?.name.orEmpty(), account?.email.orEmpty(), calendar?.colour ?: 0xFF808080, z, today(z),
            )
        } catch (e: MailFailure) {
            messenger.show(e.message)
            EventUiState(zone = z, today = today(z), gone = true)
        }
    }

    val state: StateFlow<EventUiState> = combine(loaded, deleted) { s, gone -> if (gone) s.copy(gone = true) else s }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), EventUiState(zone = zone.value, today = today(zone.value)))

    fun delete(scope: EditScope) {
        viewModelScope.reporting(messenger) {
            repository.delete(eventId, occurrence, scope)
            deleted.value = true
        }
    }

    /** This meeting and those that look like its other times. */
    fun deleteWithRelated() {
        val related = state.value.detail?.related.orEmpty()
        viewModelScope.reporting(messenger) {
            repository.deleteAll(related + eventId)
            deleted.value = true
        }
    }
}
