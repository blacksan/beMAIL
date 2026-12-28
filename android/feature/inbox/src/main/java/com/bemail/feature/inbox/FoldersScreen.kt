package com.bemail.feature.inbox

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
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
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.model.Account
import com.bemail.core.model.Draft
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn

data class AccountFolders(val account: Account, val folders: List<Folder>)

data class FoldersState(val accounts: List<AccountFolders> = emptyList(), val drafts: List<Draft> = emptyList())

class FoldersViewModel(repository: MailRepository, drafts: DraftRepository) : ViewModel() {
    val state = combine(repository.observeAccounts(), repository.observeFolders(), drafts.observeDrafts()) { accounts, folders, saved ->
        FoldersState(accounts.map { a -> AccountFolders(a, folders.filter { it.accountId == a.id }) }, saved)
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), FoldersState())
}

private fun icon(role: FolderRole): ImageVector = when (role) {
    FolderRole.INBOX -> BeIcons.Inbox
    FolderRole.SENT -> BeIcons.Send
    FolderRole.ARCHIVE -> BeIcons.Archive
    FolderRole.SPAM -> BeIcons.Spam
    FolderRole.TRASH -> BeIcons.Trash
    FolderRole.CUSTOM -> BeIcons.Folder
}

@Composable
fun FoldersScreen(viewModel: FoldersViewModel, onOpenFolder: (Folder) -> Unit, onOpenDraft: (Draft) -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Folders", subtitle = "By account", navigation = { BrandDisc() }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            if (state.drafts.isNotEmpty()) {
                item(key = "drafts") {
                    SectionLabel("Drafts")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        state.drafts.forEachIndexed { i, draft ->
                            if (i > 0) RowDivider()
                            CardRow(
                                title = draft.subject.ifBlank { "(no subject)" },
                                subtitle = draft.body.lineSequence().firstOrNull { it.isNotBlank() } ?: "Draft",
                                onClick = { onOpenDraft(draft) },
                                leading = { TintedIcon(BeIcons.Draft, MaterialTheme.colorScheme.primary) },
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
                            subtitle = "",
                            onClick = { onOpenFolder(folder) },
                            leading = { TintedIcon(icon(folder.role), MaterialTheme.colorScheme.primary) },
                        )
                    }
                }
            }
        }
    }
}
