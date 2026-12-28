package com.bemail.feature.inbox

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.MessageSummary
import com.bemail.core.ui.MessageRowModel
import com.bemail.core.ui.isToday
import com.bemail.core.ui.listTime
import com.bemail.core.ui.moveWithUndo
import java.time.Clock
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

enum class InboxFilter(val label: String, val accountId: String? = null) {
    ALL("All"), UNREAD("Unread"), WORK("Work", "work"), PERSONAL("Personal", "personal")
}

data class Section(val title: String, val rows: List<MessageRowModel>)

data class MailListState(
    val loading: Boolean = true,
    val subtitle: String = "",
    val sections: List<Section> = emptyList(),
    val filter: InboxFilter = InboxFilter.ALL,
    val searching: Boolean = false,
    val query: String = "",
    val refreshing: Boolean = false,
)

private data class Controls(
    val filter: InboxFilter = InboxFilter.ALL,
    val searching: Boolean = false,
    val query: String = "",
    val refreshing: Boolean = false,
)

internal fun MessageSummary.toRow(clock: Clock) = MessageRowModel(
    id = id,
    from = from,
    subject = subject,
    preview = preview,
    time = listTime(sentAt, clock.instant(), clock.zone),
    unread = unread,
    starred = starred,
    hasAttachments = hasAttachments,
)

/** Splits newest-first messages into Today and Earlier. */
internal fun sections(messages: List<MessageSummary>, clock: Clock): List<Section> {
    val (today, earlier) = messages.partition { isToday(it.sentAt, clock.instant(), clock.zone) }
    return listOf("Today" to today, "Earlier" to earlier)
        .filter { it.second.isNotEmpty() }
        .map { (title, list) -> Section(title, list.map { it.toRow(clock) }) }
}

/** Behind the inbox, Starred and folder lists: they differ only in [query]. */
class MailListViewModel(
    private val query: MailboxQuery,
    private val repository: MailRepository,
    private val clock: Clock,
    private val messenger: Messenger,
) : ViewModel() {
    private val controls = MutableStateFlow(Controls())

    val state: StateFlow<MailListState> = combine(
        repository.observeMessages(query),
        repository.observeAccounts(),
        repository.observeFolders(),
        controls,
    ) { messages, accounts, folders, c ->
        val needle = c.query.trim()
        val shown = messages.filter { m ->
            val matchesFilter = when (c.filter) {
                InboxFilter.ALL -> true
                InboxFilter.UNREAD -> m.unread
                else -> m.accountId == c.filter.accountId
            }
            matchesFilter && (
                needle.isEmpty() || listOf(m.subject, m.preview, m.from.name, m.from.email).any { it.contains(needle, ignoreCase = true) }
                )
        }
        val subtitle = when (query) {
            MailboxQuery.AllInboxes -> "${accounts.size} accounts · ${messages.count { it.unread }} unread"
            MailboxQuery.Starred -> "${messages.size} messages"
            is MailboxQuery.InFolder -> {
                val owner = folders.firstOrNull { it.id == query.folderId }?.accountId
                val name = accounts.firstOrNull { it.id == owner }?.name.orEmpty()
                "$name · ${messages.size} messages"
            }
        }
        MailListState(
            loading = false,
            subtitle = subtitle,
            sections = sections(shown, clock),
            filter = c.filter,
            searching = c.searching,
            query = c.query,
            refreshing = c.refreshing,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), MailListState())

    fun setFilter(filter: InboxFilter) = controls.update { it.copy(filter = filter) }
    fun setSearching(on: Boolean) = controls.update { it.copy(searching = on, query = "") }
    fun setQuery(query: String) = controls.update { it.copy(query = query) }

    fun refresh() {
        if (controls.value.refreshing) return
        controls.update { it.copy(refreshing = true) }
        viewModelScope.launch {
            repository.refresh()
            controls.update { it.copy(refreshing = false) }
            messenger.show("Demo mail: there is no server to check")
        }
    }

    fun archive(id: String) = repository.moveWithUndo(messenger, id, FolderRole.ARCHIVE)
    fun delete(id: String) = repository.moveWithUndo(messenger, id, FolderRole.TRASH)
}
