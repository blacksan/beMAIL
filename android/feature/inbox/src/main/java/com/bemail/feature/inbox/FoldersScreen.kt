package com.bemail.feature.inbox

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.DraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.data.Queued
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.model.Account
import com.bemail.core.model.Draft
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.ui.reporting
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn

data class AccountFolders(val account: Account, val folders: List<Folder>)

data class FoldersState(
    val accounts: List<AccountFolders> = emptyList(),
    val drafts: List<Draft> = emptyList(),
    val outbox: List<Queued> = emptyList(),
)

class FoldersViewModel(
    private val repository: MailRepository,
    drafts: DraftRepository,
    private val messenger: Messenger,
    private val scope: CoroutineScope,
) : ViewModel() {
    val state = combine(
        repository.observeAccounts(),
        repository.observeFolders(),
        drafts.observeDrafts(),
        repository.observeOutbox(),
    ) { accounts, folders, saved, outbox ->
        // A message on its way out is listed once, in the outbox.
        val queued = outbox.map { it.ticket.draftId }.toSet()
        FoldersState(
            accounts.map { a -> AccountFolders(a, folders.filter { it.accountId == a.id }) },
            saved.filter { it.id !in queued },
            outbox,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), FoldersState())

    /** Takes a waiting message back to drafts. */
    fun cancel(item: Queued) {
        scope.reporting(messenger) {
            messenger.show(if (repository.cancelSend(item.ticket)) "Moved back to drafts" else "Too late: it has already been sent")
        }
    }
}

private fun icon(role: FolderRole): ImageVector = when (role) {
    FolderRole.INBOX -> BeIcons.Inbox
    FolderRole.SENT -> BeIcons.Send
    FolderRole.DRAFTS -> BeIcons.Draft
    FolderRole.ARCHIVE -> BeIcons.Archive
    FolderRole.SPAM -> BeIcons.Spam
    FolderRole.TRASH -> BeIcons.Trash
    FolderRole.CUSTOM -> BeIcons.Folder
}

@Composable
fun FoldersScreen(viewModel: FoldersViewModel, onOpenFolder: (Folder) -> Unit, onOpenDraft: (Draft) -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Folders", subtitle = "By account", navigation = { BrandDisc() }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            if (state.outbox.isNotEmpty()) {
                item(key = "outbox") {
                    SectionLabel("Outbox")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        state.outbox.forEachIndexed { i, queued ->
                            if (i > 0) RowDivider()
                            CardRow(
                                title = queued.summary.subject.ifBlank { "(no subject)" },
                                subtitle = queued.problem?.let { "Waiting to try again. $it" } ?: "Waiting to be sent",
                                leading = { TintedIcon(BeIcons.Outbox, scheme.primary) },
                                trailing = { TextButton(onClick = { viewModel.cancel(queued) }) { Text("Cancel") } },
                            )
                        }
                    }
                }
            }
            if (state.drafts.isNotEmpty()) {
                item(key = "drafts") {
                    SectionLabel("Drafts")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        state.drafts.forEachIndexed { i, draft ->
                            if (i > 0) RowDivider()
                            val problem = draft.error
                            CardRow(
                                title = draft.subject.ifBlank { "(no subject)" },
                                subtitle = when {
                                    draft.maybeSent -> problem ?: "It may or may not have been sent"
                                    problem != null -> "Not sent. $problem"
                                    else -> draft.body.lineSequence().firstOrNull { it.isNotBlank() } ?: "Draft"
                                },
                                onClick = { onOpenDraft(draft) },
                                leading = { TintedIcon(BeIcons.Draft, if (problem != null) scheme.error else scheme.primary) },
                            )
                        }
                    }
                }
            }
            items(state.accounts, key = { it.account.id }) { group ->
                SectionLabel("${group.account.name} · ${group.account.kind.label}")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    group.folders.forEachIndexed { i, folder ->
                        if (i > 0) RowDivider()
                        CardRow(
                            title = folder.name,
                            subtitle = if (folder.unread > 0) "${folder.unread} unread" else "",
                            onClick = { onOpenFolder(folder) },
                            leading = { TintedIcon(icon(folder.role), scheme.primary) },
                        )
                    }
                    if (group.folders.isEmpty()) {
                        CardRow("No folders yet", "They appear after the first check", leading = { TintedIcon(BeIcons.Folder, scheme.primary) })
                    }
                }
            }
            if (state.accounts.isEmpty()) {
                item(key = "none") { EmptyState(BeIcons.Folder, "No folders", "Add an account to see its folders.") }
            }
        }
    }
}
