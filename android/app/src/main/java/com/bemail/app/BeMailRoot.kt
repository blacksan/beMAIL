package com.bemail.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.navigation3.rememberViewModelStoreNavEntryDecorator
import androidx.navigation3.runtime.NavEntryDecorator
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.scene.Scene
import androidx.navigation3.ui.NavDisplay
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.FloatingNavBar
import com.bemail.core.designsystem.component.FloatingNavBarSpace
import com.bemail.core.designsystem.component.LocalBottomBarSpace
import com.bemail.core.designsystem.component.NavItem
import com.bemail.core.designsystem.component.SideRail
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.MailboxQuery
import com.bemail.feature.accounts.AccountsScreen
import com.bemail.feature.accounts.AccountsViewModel
import com.bemail.feature.accounts.AddAccountScreen
import com.bemail.feature.accounts.AddProviderScreen
import com.bemail.feature.accounts.SignInScreen
import com.bemail.feature.compose.ComposeArgs
import com.bemail.feature.compose.ComposeScreen
import com.bemail.feature.compose.ComposeViewModel
import com.bemail.feature.inbox.FolderScreen
import com.bemail.feature.inbox.FoldersScreen
import com.bemail.feature.inbox.FoldersViewModel
import com.bemail.feature.inbox.InboxScreen
import com.bemail.feature.inbox.MailListViewModel
import com.bemail.feature.inbox.StarredScreen
import com.bemail.feature.message.MessageScreen
import com.bemail.feature.message.MessageViewModel
import com.bemail.feature.settings.LicencesScreen
import com.bemail.feature.settings.MoreScreen
import com.bemail.feature.settings.SettingsViewModel
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

private val tabKeys: List<NavKey> = listOf(InboxKey, StarredKey, FoldersKey, AccountsKey, MoreKey)

private val tabItems = listOf(
    NavItem("Inbox", BeIcons.Inbox),
    NavItem("Starred", BeIcons.Star),
    NavItem("Folders", BeIcons.Folder),
    NavItem("Accounts", BeIcons.Accounts),
    NavItem("More", BeIcons.More),
)

/** The tab a page was opened from: the last tab on the stack. */
private fun tabOf(stack: List<NavKey>): Int = tabKeys.indexOf(stack.lastOrNull { it in tabKeys }).coerceAtLeast(0)

private fun isTab(scene: Scene<NavKey>): Boolean = scene.entries.lastOrNull()?.contentKey in tabKeys.map { it.toString() }

/** Width from which the list and the open message sit side by side. */
private val TwoPaneWidth = 840.dp
private val RailWidth = 600.dp

@Composable
fun BeMailRoot(container: AppContainer, initial: List<NavKey> = listOf(InboxKey)) {
    val backStack = rememberNavBackStack(*initial.toTypedArray())
    val snackbars = remember { SnackbarHostState() }
    /** The tab the bar's selection moves from. */
    var previousTab by rememberSaveable { mutableIntStateOf(tabOf(initial)) }

    fun push(key: NavKey) {
        if (backStack.lastOrNull() != key) backStack.add(key)
    }

    fun back() {
        if (backStack.size > 1) backStack.removeAt(backStack.lastIndex)
    }

    fun selectTab(index: Int) {
        val key = tabKeys[index]
        if (backStack.lastOrNull() == key) return
        previousTab = tabOf(backStack)
        backStack.add(InboxKey)
        while (backStack.size > 1) backStack.removeAt(0)
        if (key != InboxKey) backStack.add(key)
    }

    LaunchedEffect(container.messenger) {
        container.messenger.messages.collectLatest { message ->
            val result = withTimeoutOrNull(message.millis) {
                snackbars.showSnackbar(message.text, message.actionLabel, duration = SnackbarDuration.Indefinite)
            }
            if (result == SnackbarResult.ActionPerformed) message.onAction()
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        val rail = maxWidth >= RailWidth
        val twoPane = maxWidth >= TwoPaneWidth

        // Part of the tab's page, so that it moves with the page.
        val withBar: @Composable (Int, @Composable () -> Unit) -> Unit = { index, content ->
            if (rail) {
                content()
            } else {
                var selected by remember { mutableIntStateOf(previousTab) }
                LaunchedEffect(index) {
                    selected = index
                    previousTab = index
                }
                Box(Modifier.fillMaxSize()) {
                    CompositionLocalProvider(LocalBottomBarSpace provides FloatingNavBarSpace, content = content)
                    FloatingNavBar(tabItems, selected, ::selectTab, Modifier.align(Alignment.BottomCenter))
                }
            }
        }

        Row(Modifier.fillMaxSize()) {
            if (rail) SideRail(tabItems, tabOf(backStack), ::selectTab)
            Box(Modifier.weight(1f).fillMaxHeight().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))) {
                    NavDisplay(
                        backStack = backStack,
                        modifier = Modifier.fillMaxSize().clipToBounds().background(Color.Black),
                        onBack = { back() },
                        entryDecorators = listOf(
                            rememberSaveableStateHolderNavEntryDecorator(),
                            rememberViewModelStoreNavEntryDecorator(),
                            remember {
                                NavEntryDecorator<NavKey> { entry ->
                                    // Opaque, as pages lie on top of each other while they move.
                                    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) { entry.Content() }
                                }
                            },
                        ),
                        transitionSpec = openPage(::isTab),
                        popTransitionSpec = closePage(::isTab),
                        predictivePopTransitionSpec = swipePageAway(),
                        entryProvider = entryProvider {
                            entry<InboxKey> {
                                withBar(0) {
                                    ListAndDetail(container, twoPane, ::push) { selected, open ->
                                        InboxScreen(
                                            viewModel = listViewModel(container, MailboxQuery.AllInboxes),
                                            onOpenMessage = open,
                                            onCompose = { push(ComposeKey(ComposeMode.NEW)) },
                                            selectedId = selected,
                                        )
                                    }
                                }
                            }
                            entry<StarredKey> {
                                withBar(1) {
                                    ListAndDetail(container, twoPane, ::push) { selected, open ->
                                        StarredScreen(listViewModel(container, MailboxQuery.Starred), open, selected)
                                    }
                                }
                            }
                            entry<FoldersKey> {
                                withBar(2) {
                                    FoldersScreen(
                                        viewModel = viewModel { FoldersViewModel(container.mail, container.drafts) },
                                        onOpenFolder = { push(FolderKey(it.id, it.name)) },
                                        onOpenDraft = { push(ComposeKey(ComposeMode.NEW, draftId = it.id)) },
                                    )
                                }
                            }
                            entry<FolderKey> { key ->
                                FolderScreen(
                                    viewModel = listViewModel(container, MailboxQuery.InFolder(key.folderId)),
                                    title = key.title,
                                    onBack = ::back,
                                    onOpenMessage = { push(MessageKey(it)) },
                                )
                            }
                            entry<MessageKey> { key -> Message(container, key.id, ::back, ::push) }
                            entry<ComposeKey> { key ->
                                val args = ComposeArgs(key.mode, key.messageId, key.draftId)
                                ComposeScreen(
                                    viewModel = viewModel {
                                        ComposeViewModel(
                                            args, container.mail, container.drafts, container.messenger,
                                            container.clock, container.scope,
                                        )
                                    },
                                    mode = key.mode,
                                    onClose = ::back,
                                    onUndoSend = { push(ComposeKey(ComposeMode.NEW, draftId = it)) },
                                )
                            }
                            entry<AccountsKey> {
                                withBar(3) {
                                    AccountsScreen(
                                        viewModel = viewModel { AccountsViewModel(container.mail, container.clock) },
                                        onCheckMail = {
                                            container.scope.launch {
                                                container.mail.refresh()
                                                container.messenger.show("Demo mail: there is no server to check")
                                            }
                                        },
                                        onOpenAccount = { selectTab(tabKeys.indexOf(FoldersKey)) },
                                        onAddAccount = { push(AddProviderKey) },
                                    )
                                }
                            }
                            entry<AddProviderKey> {
                                AddProviderScreen(::back, { push(SignInKey(it)) }, { push(AddAccountKey(it)) })
                            }
                            entry<SignInKey> { key -> SignInScreen(key.kind, ::back) }
                            entry<AddAccountKey> { key -> AddAccountScreen(key.kind, ::back) }
                            entry<MoreKey> {
                                withBar(4) {
                                    MoreScreen(
                                        viewModel = viewModel { SettingsViewModel(container.settings) },
                                        version = BuildConfig.VERSION_NAME,
                                        onLicences = { push(LicencesKey) },
                                    )
                                }
                            }
                            entry<LicencesKey> { LicencesScreen(::back) }
                        },
                    )
            }
        }
        SnackbarHost(
            snackbars,
            Modifier.align(Alignment.BottomCenter).navigationBarsPadding().imePadding().padding(bottom = 92.dp),
        ) { Snackbar(it) }
    }
}

@Composable
private fun listViewModel(container: AppContainer, query: MailboxQuery): MailListViewModel =
    viewModel(key = "list-$query") { MailListViewModel(query, container.mail, container.clock, container.messenger) }

@Composable
private fun Message(
    container: AppContainer,
    id: String,
    onBack: () -> Unit,
    push: (NavKey) -> Unit,
    onOpen: (String) -> Unit = { push(MessageKey(it)) },
) {
    MessageScreen(
        viewModel = viewModel(key = "message-$id") { MessageViewModel(id, container.mail, container.clock, container.messenger) },
        onBack = onBack,
        onReply = { push(ComposeKey(ComposeMode.REPLY, it)) },
        onForward = { push(ComposeKey(ComposeMode.FORWARD, it)) },
        onOpenMessage = onOpen,
    )
}

/** On a wide window a tapped message opens beside its list; otherwise on its own screen. */
@Composable
private fun ListAndDetail(
    container: AppContainer,
    twoPane: Boolean,
    push: (NavKey) -> Unit,
    list: @Composable (selected: String?, open: (String) -> Unit) -> Unit,
) {
    var selected by rememberSaveable { mutableStateOf<String?>(null) }
    if (!twoPane) {
        list(null) { push(MessageKey(it)) }
        return
    }
    BackHandler(enabled = selected != null) { selected = null }
    Row(Modifier.fillMaxSize()) {
        Box(Modifier.weight(0.42f).fillMaxHeight()) { list(selected) { selected = it } }
        Box(Modifier.weight(0.58f).fillMaxHeight()) {
            val id = selected
            if (id == null) {
                EmptyState(BeIcons.Mail, "Pick a message", "It opens here.", Modifier.align(Alignment.Center))
            } else {
                CompositionLocalProvider(LocalBottomBarSpace provides 0.dp) {
                    androidx.compose.runtime.key(id) {
                        Message(container, id, { selected = null }, push) { selected = it }
                    }
                }
            }
        }
    }
}
