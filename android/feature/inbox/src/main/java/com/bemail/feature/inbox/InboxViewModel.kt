package com.bemail.feature.inbox

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.ChipItem
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.Account
import com.bemail.core.model.AccountStatus
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailFailure
import com.bemail.core.model.MailList
import com.bemail.core.model.MailQuery
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.MessageSummary
import com.bemail.core.ui.MessageRowModel
import com.bemail.core.ui.listTime
import com.bemail.core.ui.moveWithUndo
import com.bemail.core.ui.reporting
import java.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

const val FILTER_ALL = "all"
const val FILTER_UNREAD = "unread"
private const val ACCOUNT = "account:"

/** The shortest time the refresh indicator stays: it only leaves properly once the screen has drawn it. */
const val MIN_REFRESH_MILLIS = 600L

/** The indicator never stays longer; a slower check goes on without it. */
const val MAX_REFRESH_MILLIS = 5_000L

/** Rows read above and below what is on screen. */
private const val MARGIN = 40

/** The key of an account's filter chip. */
fun accountFilter(accountId: String) = ACCOUNT + accountId

/** An account that needs attention or is out of reach. */
data class AccountNotice(val accountId: String, val name: String, val text: String, val needsUser: Boolean)

data class MailListState(
    val loading: Boolean = true,
    val subtitle: String = "",
    /** The whole list; only [rows] near the screen are read. */
    val ids: List<String> = emptyList(),
    /** How many of the first [ids] are from today. */
    val today: Int = 0,
    val rows: Map<String, MessageRowModel> = emptyMap(),
    val chips: List<ChipItem> = emptyList(),
    val filter: String = FILTER_ALL,
    val searching: Boolean = false,
    val query: String = "",
    val refreshing: Boolean = false,
    val notices: List<AccountNotice> = emptyList(),
    /** Deleting from the trash is for good, so it is confirmed: the message waiting for that. */
    val confirmDelete: String? = null,
)

private data class Controls(
    val filter: String = FILTER_ALL,
    val searching: Boolean = false,
    val query: String = "",
    val refreshing: Boolean = false,
    val confirmDelete: String? = null,
)

private data class Loaded(val list: MailList, val rows: Map<String, MessageRowModel>)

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

private fun chips(accounts: List<Account>): List<ChipItem> = buildList {
    add(ChipItem(FILTER_ALL, "All"))
    add(ChipItem(FILTER_UNREAD, "Unread"))
    if (accounts.size > 1) accounts.forEach { add(ChipItem(accountFilter(it.id), it.name)) }
}

private fun subtitle(box: MailboxQuery, accounts: List<Account>, folders: List<Folder>, count: Int): String {
    val downloading = accounts.map { it.status }.filterIsInstance<AccountStatus.Syncing>().firstOrNull()
    if (downloading != null) return "Downloading ${downloading.done} of ${downloading.total}"
    return when (box) {
        MailboxQuery.AllInboxes -> {
            val unread = accounts.filter { it.inAllInboxes }.sumOf { it.unread }
            val who = if (accounts.size == 1) accounts[0].email else "${accounts.size} accounts"
            "$who · $unread unread"
        }
        is MailboxQuery.InFolder -> {
            val owner = folders.firstOrNull { it.id == box.folderId }?.accountId
            "${accounts.firstOrNull { it.id == owner }?.name.orEmpty()} · $count messages"
        }
        else -> "$count messages"
    }
}

private fun notices(accounts: List<Account>): List<AccountNotice> = accounts.mapNotNull { account ->
    when (val status = account.status) {
        is AccountStatus.Failed -> AccountNotice(account.id, account.name, status.text, needsUser = true)
        is AccountStatus.Offline -> AccountNotice(account.id, account.name, "Can't be reached. Showing the mail on this phone.", needsUser = false)
        else -> null
    }
}

/** Behind the inbox, Starred and folder lists: they differ only in [box]. */
@OptIn(ExperimentalCoroutinesApi::class)
class MailListViewModel(
    private val box: MailboxQuery,
    private val repository: MailRepository,
    private val clock: Clock,
    private val messenger: Messenger,
    /** Outlives the screen: actions finish and can be undone after it closes. */
    private val scope: CoroutineScope,
) : ViewModel() {
    private val controls = MutableStateFlow(Controls())
    private val window = MutableStateFlow(0..MARGIN)

    private fun query(c: Controls) = MailQuery(
        box = box,
        accountId = c.filter.removePrefix(ACCOUNT).takeIf { c.filter.startsWith(ACCOUNT) },
        unreadOnly = c.filter == FILTER_UNREAD,
        search = c.query.trim(),
    )

    private fun todayStart() = clock.instant().atZone(clock.zone).toLocalDate().atStartOfDay(clock.zone).toInstant()

    private val loaded = combine(
        controls.map(::query).distinctUntilChanged().flatMapLatest { repository.observeList(it, todayStart()) },
        window,
        ::Pair,
    ).mapLatest { (list, shown) ->
        val from = (shown.first - MARGIN).coerceIn(0, list.ids.size)
        val to = (shown.last + MARGIN + 1).coerceIn(from, list.ids.size)
        val rows = try {
            repository.rows(list.ids.subList(from, to))
        } catch (e: MailFailure) {
            messenger.show(e.message)
            emptyList()
        }
        Loaded(list, rows.associate { it.id to it.toRow(clock) })
    }

    val state: StateFlow<MailListState> = combine(
        loaded,
        repository.observeAccounts(),
        repository.observeFolders(),
        controls,
    ) { shown, accounts, folders, c ->
        MailListState(
            loading = false,
            subtitle = subtitle(box, accounts, folders, shown.list.ids.size),
            ids = shown.list.ids,
            today = shown.list.today.coerceAtMost(shown.list.ids.size),
            rows = shown.rows,
            chips = chips(accounts),
            filter = c.filter,
            searching = c.searching,
            query = c.query,
            refreshing = c.refreshing,
            notices = notices(accounts),
            confirmDelete = c.confirmDelete,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), MailListState())

    /** The rows now on screen, by position. */
    fun onVisible(first: Int, last: Int) {
        // Only moved in steps, so that scrolling does not read on every frame.
        val current = window.value
        if (first < current.first - MARGIN / 2 || last > current.last + MARGIN / 2 || first > current.first + MARGIN / 2) {
            window.value = first.coerceAtLeast(0)..last.coerceAtLeast(0)
        }
    }

    fun setFilter(filter: String) {
        window.value = 0..MARGIN
        controls.update { it.copy(filter = filter) }
    }

    fun setSearching(on: Boolean) = controls.update { it.copy(searching = on, query = "") }
    fun setQuery(query: String) {
        window.value = 0..MARGIN
        controls.update { it.copy(query = query) }
    }

    fun refresh() {
        if (controls.value.refreshing) return
        controls.update { it.copy(refreshing = true) }
        viewModelScope.launch {
            try {
                val shortest = launch { delay(MIN_REFRESH_MILLIS) }
                val check = async { repository.refresh() }
                // The limit holds whatever the check is waiting for.
                withTimeoutOrNull(MAX_REFRESH_MILLIS) { check.await() }?.let { messenger.show(it) }
                shortest.join()
            } finally {
                controls.update { it.copy(refreshing = false) }
            }
        }
    }

    fun archive(id: String) = repository.moveWithUndo(scope, messenger, id, FolderRole.ARCHIVE)

    fun delete(id: String) {
        scope.reporting(messenger) {
            val folder = repository.folderOf(id)
            val trash = repository.observeFolders().first().any { it.id == folder && it.role == FolderRole.TRASH }
            if (trash) {
                controls.update { it.copy(confirmDelete = id) }
            } else {
                repository.moveWithUndo(scope, messenger, id, FolderRole.TRASH)
            }
        }
    }

    fun confirmDelete(yes: Boolean) {
        val id = controls.value.confirmDelete ?: return
        controls.update { it.copy(confirmDelete = null) }
        if (yes) scope.reporting(messenger) { repository.deleteForever(id) }
    }
}
