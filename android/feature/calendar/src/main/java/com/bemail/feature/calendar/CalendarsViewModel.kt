package com.bemail.feature.calendar

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.CalendarRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.CalendarStatus
import com.bemail.core.model.MailFailure
import com.bemail.core.ui.listTime
import com.bemail.core.ui.reporting
import java.net.URI
import java.net.URISyntaxException
import java.time.Clock
import java.time.ZoneId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.stateIn

private const val SYNC_MILLIS = 30_000L

data class AccountCalendars(
    val accountId: String,
    val name: String,
    val email: String,
    val status: CalendarStatus,
    val statusText: String,
    /** The address given by hand, or empty. */
    val address: String,
    val calendars: List<CalendarInfo>,
)

data class CalendarsUiState(val accounts: List<AccountCalendars> = emptyList(), val loaded: Boolean = false) {
    /** The line under "Calendars" on the More screen. */
    val summary: String get() = if (loaded) calendarSummary(accounts.flatMap { it.calendars }, accounts.map { it.status }) else ""
}

internal fun calendarSummary(calendars: List<CalendarInfo>, statuses: List<CalendarStatus>): String {
    val problem = when {
        statuses.any { it is CalendarStatus.NeedsPassword } -> "needs a password"
        statuses.any { it is CalendarStatus.Failed } -> "could not be read"
        statuses.any { it is CalendarStatus.Offline } -> "offline"
        else -> null
    }
    return when {
        calendars.isNotEmpty() -> "${calendars.count { it.shown }} shown · ${problem ?: "up to date"}"
        problem != null -> problem.replaceFirstChar { it.uppercase() }
        statuses.any { it is CalendarStatus.New } -> "Looking"
        statuses.isNotEmpty() && statuses.all { it is CalendarStatus.Off } -> "Off"
        else -> "None found"
    }
}

/** An https address with a host, or null. */
internal fun calendarAddress(typed: String): String? {
    val text = typed.trim()
    val url = if ("://" in text) text else "https://$text"
    return try {
        val uri = URI(url)
        url.takeIf { uri.scheme.equals("https", ignoreCase = true) && !uri.host.isNullOrEmpty() && uri.userInfo == null }
    } catch (e: URISyntaxException) {
        null
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class CalendarsViewModel(
    private val repository: CalendarRepository,
    mail: MailRepository,
    private val clock: Clock,
    zone: StateFlow<ZoneId>,
    private val messenger: Messenger,
    /** Outlives the screen: a change made just before leaving is still made. */
    private val scope: CoroutineScope,
) : ViewModel() {
    private val accounts = mail.observeAccounts().map { list -> list.map { Triple(it.id, it.name, it.email) } }.distinctUntilChanged()

    val state: StateFlow<CalendarsUiState> = combine(accounts, repository.observeChanges(), zone) { list, _, z -> list to z }
        .mapLatest { (list, z) ->
            try {
                val calendars = repository.calendars()
                CalendarsUiState(
                    list.map { (id, name, email) ->
                        val status = repository.status(id)
                        AccountCalendars(
                            id, name, email, status, describe(status, z), repository.address(id).orEmpty(),
                            calendars.filter { it.accountId == id },
                        )
                    },
                    loaded = true,
                )
            } catch (e: MailFailure) {
                messenger.show(e.message)
                null
            }
        }
        .filterNotNull()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), CalendarsUiState())

    private fun describe(status: CalendarStatus, zone: ZoneId): String = when (status) {
        CalendarStatus.Off -> "Off"
        CalendarStatus.New -> "Not checked yet"
        CalendarStatus.NotFound -> "No calendar found on the server"
        is CalendarStatus.UpToDate -> "Up to date"
        is CalendarStatus.Offline -> "Offline since ${listTime(status.since, clock.instant(), zone)}"
        CalendarStatus.NeedsPassword -> "The password was not accepted"
        is CalendarStatus.Failed -> status.text
    }

    fun setShown(id: Long, shown: Boolean) = scope.reporting(messenger) { repository.setShown(id, shown) }

    fun setDefault(id: Long) = scope.reporting(messenger) { repository.setDefault(id) }

    fun setEnabled(accountId: String, on: Boolean) = scope.reporting(messenger) {
        repository.setEnabled(accountId, on)
        if (on) repository.refresh(SYNC_MILLIS)
    }

    fun setAddress(accountId: String, url: String?) = scope.reporting(messenger) {
        repository.setAddress(accountId, url)
        repository.refresh(SYNC_MILLIS)
    }

    fun lookAgain() = scope.reporting(messenger) { repository.refresh(SYNC_MILLIS) }
}
