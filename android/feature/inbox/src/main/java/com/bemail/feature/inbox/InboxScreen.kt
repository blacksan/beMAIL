package com.bemail.feature.inbox

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.ChipRow
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.FloatingPill
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.ScreenFab
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import kotlinx.coroutines.flow.distinctUntilChanged

/** The brand envelope in the header's left slot; decorative. */
@Composable
fun BrandDisc() {
    TintedIcon(BeIcons.Mail, MaterialTheme.colorScheme.primary, size = 52.dp, iconSize = 28.dp)
}

@Composable
fun InboxScreen(
    viewModel: MailListViewModel,
    onOpenMessage: (String) -> Unit,
    onCompose: () -> Unit,
    selectedId: String? = null,
    onEditAccount: (String) -> Unit = {},
    /** Something to say about the app itself, above everything else. */
    banner: (@Composable () -> Unit)? = null,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    BackHandler(enabled = state.searching) { viewModel.setSearching(false) }
    Box(Modifier.fillMaxSize()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = 64.dp,
            pinned = state.searching,
            topBar = {
                if (state.searching) {
                    SearchBar(state.query, viewModel::setQuery) { viewModel.setSearching(false) }
                } else {
                    PillTopBar(
                        title = "All inboxes",
                        subtitle = state.subtitle,
                        navigation = { BrandDisc() },
                        action = { PillIconButton(LineIcons.Search, "Search mail", { viewModel.setSearching(true) }) },
                    )
                }
            },
        ) { padding ->
            val empty = if (state.query.isBlank() && state.filter == FILTER_ALL) "New mail appears here." else "No messages match."
            MailLazyList(viewModel, state, listState, padding, selectedId, onOpenMessage, "Nothing here", empty) {
                if (banner != null) item(key = "banner") { banner() }
                items(state.notices, key = { "notice-${it.accountId}" }) { notice ->
                    NoticeCard(notice) { onEditAccount(notice.accountId) }
                }
                item(key = "filters") {
                    ChipRow(state.chips, state.filter, viewModel::setFilter, Modifier.fillMaxWidth().padding(horizontal = 16.dp))
                }
            }
        }
        ScreenFab("Compose", BeIcons.Compose, onCompose)
    }
}

@Composable
private fun NoticeCard(notice: AccountNotice, onClick: () -> Unit) {
    val color = if (notice.needsUser) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary
    AppCard(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp)) {
        CardRow(
            title = if (notice.needsUser) "${notice.name} needs attention" else "${notice.name} is offline",
            subtitle = notice.text,
            onClick = onClick,
            leading = { TintedIcon(if (notice.needsUser) BeIcons.Lock else BeIcons.Cloud, color) },
        )
    }
}

@Composable
private fun SearchBar(query: String, onQuery: (String) -> Unit, onClose: () -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    // Held here so the cursor does not wait for the filtered list to come back.
    var text by rememberSaveable { mutableStateOf(query) }
    Box(
        Modifier
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
            .padding(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 8.dp),
    ) {
        FloatingPill {
            PillIconButton(LineIcons.Back, "Close search", onClose)
            Box(Modifier.weight(1f).padding(horizontal = 8.dp), contentAlignment = Alignment.CenterStart) {
                if (text.isEmpty()) {
                    Text("Search mail", style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                BasicTextField(
                    value = text,
                    onValueChange = {
                        text = it
                        onQuery(it)
                    },
                    singleLine = true,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    modifier = Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = "Search mail" },
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun MailLazyList(
    viewModel: MailListViewModel,
    state: MailListState,
    listState: LazyListState,
    padding: PaddingValues,
    selectedId: String?,
    onOpenMessage: (String) -> Unit,
    emptyTitle: String,
    emptyMessage: String,
    header: androidx.compose.foundation.lazy.LazyListScope.() -> Unit = {},
) {
    val pull = rememberPullToRefreshState()
    val actions = RowActions(open = onOpenMessage, archive = viewModel::archive, delete = viewModel::delete)
    LaunchedEffect(viewModel, listState) {
        snapshotFlow {
            val visible = listState.layoutInfo.visibleItemsInfo
            (visible.firstOrNull()?.index ?: 0) to (visible.lastOrNull()?.index ?: 0)
        }.distinctUntilChanged().collect { (first, last) -> viewModel.onVisible(first, last) }
    }
    if (state.confirmDelete != null) {
        AlertDialog(
            onDismissRequest = { viewModel.confirmDelete(false) },
            title = { Text("Delete for good?") },
            text = { Text("It is removed from this phone and from the server. This cannot be undone.") },
            confirmButton = { TextButton(onClick = { viewModel.confirmDelete(true) }) { Text("Delete") } },
            dismissButton = { TextButton(onClick = { viewModel.confirmDelete(false) }) { Text("Cancel") } },
        )
    }
    // Material only moves the indicator away when it sees the refresh start and end, so it is also sent
    // away here after every pull and every refresh.
    var pulls by remember { mutableIntStateOf(0) }
    LaunchedEffect(pull, state.refreshing, pulls) {
        if (!state.refreshing) pull.animateToHidden()
    }
    // Tagged only while it shows, so that tests can tell that it has gone.
    val indicatorShown by remember(pull) { derivedStateOf { pull.distanceFraction > 0f } }
    val indicator = if (state.refreshing || indicatorShown) {
        Modifier.testTag("refreshIndicator").semantics { contentDescription = "Checking for mail" }
    } else {
        Modifier
    }
    PullToRefreshBox(
        isRefreshing = state.refreshing,
        onRefresh = {
            pulls++
            viewModel.refresh()
        },
        state = pull,
        indicator = {
            PullToRefreshDefaults.LoadingIndicator(
                state = pull,
                isRefreshing = state.refreshing,
                modifier = indicator.align(Alignment.TopCenter).padding(top = padding.calculateTopPadding()),
            )
        },
    ) {
        LazyColumn(Modifier.fillMaxSize().testTag("mailList"), state = listState, contentPadding = padding) {
            header()
            mailSections(state, selectedId, actions)
            if (!state.loading && state.ids.isEmpty()) {
                item(key = "empty") { EmptyState(BeIcons.Inbox, emptyTitle, emptyMessage) }
            }
        }
    }
}

@Composable
fun StarredScreen(viewModel: MailListViewModel, onOpenMessage: (String) -> Unit, selectedId: String? = null) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Starred", subtitle = state.subtitle, navigation = { BrandDisc() }) },
    ) { padding ->
        MailLazyList(
            viewModel, state, listState, padding, selectedId, onOpenMessage,
            "No starred mail", "Star a message to keep it here.",
        )
    }
}

@Composable
fun FolderScreen(viewModel: MailListViewModel, title: String, onBack: () -> Unit, onOpenMessage: (String) -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar(title, subtitle = state.subtitle, navigation = { PillIconButton(LineIcons.Back, "Back", onBack) }) },
    ) { padding ->
        MailLazyList(viewModel, state, listState, padding, null, onOpenMessage, "Empty folder", "There is no mail here.")
    }
}
