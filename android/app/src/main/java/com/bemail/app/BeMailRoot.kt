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
import androidx.compose.runtime.key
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
import com.bemail.core.model.AccountKind
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.MailboxQuery
import com.bemail.feature.accounts.AccountForm
import com.bemail.feature.accounts.AccountFormViewModel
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
import com.bemail.feature.settings.PrivacyScreen
import com.bemail.feature.settings.SettingsViewModel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.emptyFlow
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

private val addFlow: (NavKey?) -> Boolean = { it is AddProviderKey || it is SignInKey || it is AddAccountKey }

@Composable
fun BeMailRoot(
    env: AppEnv,
    initial: List<NavKey> = listOf(InboxKey),
    /** No account yet: everything starts at the welcome screen. */
    welcome: Boolean = false,
    requests: Flow<NavKey> = emptyFlow(),
    onNotificationSettings: () -> Unit = {},
    /** Off only for tests that take pictures of the account form. */
    secureForms: Boolean = true,
) {
    // Adding the first account, or removing the last, starts the stack afresh.
    key(welcome) {
        Pages(env, if (welcome) listOf(WelcomeKey) else initial, welcome, requests, onNotificationSettings, secureForms)
    }
}

@Composable
private fun Pages(
    env: AppEnv,
    initial: List<NavKey>,
    welcome: Boolean,
    requests: Flow<NavKey>,
    onNotificationSettings: () -> Unit,
    secureForms: Boolean,
) {
    val backStack = rememberNavBackStack(*initial.toTypedArray())
    val mode = if (env.mail.isDemo) "demo" else "real"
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

    fun leaveAddFlow() {
        while (backStack.size > 1 && addFlow(backStack.lastOrNull())) back()
    }

    fun setDemo(on: Boolean) {
        env.scope.launch { env.settings.setDemo(on) }
    }

    if (!welcome) {
        LaunchedEffect(requests) { requests.collect { push(it) } }
    }

    LaunchedEffect(env.messenger) {
        env.messenger.messages.collectLatest { message ->
            val result = withTimeoutOrNull(message.millis) {
                snackbars.showSnackbar(message.text, message.actionLabel, duration = SnackbarDuration.Indefinite)
            }
            if (result == SnackbarResult.ActionPerformed) message.onAction()
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        val rail = maxWidth >= RailWidth && !welcome
        val twoPane = maxWidth >= TwoPaneWidth && !welcome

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
                            entry<WelcomeKey> {
                                WelcomeScreen(onAddAccount = { push(AddProviderKey) }, onDemo = { setDemo(true) })
                            }
                            entry<InboxKey> {
                                withBar(0) {
                                    ListAndDetail(env, mode, twoPane, ::push) { selected, open ->
                                        InboxScreen(
                                            viewModel = listViewModel(env, mode, MailboxQuery.AllInboxes),
                                            onOpenMessage = open,
                                            onCompose = { push(ComposeKey(ComposeMode.NEW)) },
                                            selectedId = selected,
                                            onEditAccount = { push(AddAccountKey(AccountKind.IMAP, accountId = it)) },
                                            onLeaveDemo = if (env.mail.isDemo) {
                                                { setDemo(false) }
                                            } else {
                                                null
                                            },
                                        )
                                    }
                                }
                            }
                            entry<StarredKey> {
                                withBar(1) {
                                    ListAndDetail(env, mode, twoPane, ::push) { selected, open ->
                                        StarredScreen(listViewModel(env, mode, MailboxQuery.Starred), open, selected)
                                    }
                                }
                            }
                            entry<FoldersKey> {
                                withBar(2) {
                                    FoldersScreen(
                                        viewModel = viewModel(key = "$mode-folders") {
                                            FoldersViewModel(env.mail, env.drafts, env.messenger, env.scope)
                                        },
                                        onOpenFolder = { push(FolderKey(it.id, it.name)) },
                                        onOpenDraft = { push(ComposeKey(ComposeMode.NEW, draftId = it.id)) },
                                    )
                                }
                            }
                            entry<FolderKey> { key ->
                                FolderScreen(
                                    viewModel = listViewModel(env, mode, MailboxQuery.InFolder(key.folderId)),
                                    title = key.title,
                                    onBack = ::back,
                                    onOpenMessage = { push(MessageKey(it)) },
                                )
                            }
                            entry<MessageKey> { key -> Message(env, mode, key.id, ::back, ::push) }
                            entry<ComposeKey> { key ->
                                val args = ComposeArgs(key.mode, key.messageId, key.draftId)
                                ComposeScreen(
                                    viewModel = viewModel(key = "$mode-compose-${args.id}") {
                                        ComposeViewModel(
                                            args, env.mail, env.drafts, env.staging, env.messenger,
                                            env.clock, env.scope,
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
                                        viewModel = viewModel(key = "$mode-accounts") {
                                            AccountsViewModel(env.mail, env.clock, env.accounts)
                                        },
                                        onCheckMail = {
                                            env.scope.launch { env.messenger.show(env.mail.refresh() ?: "Mail checked") }
                                        },
                                        onOpenAccount = {
                                            if (env.accounts == null) {
                                                selectTab(tabKeys.indexOf(FoldersKey))
                                            } else {
                                                push(AddAccountKey(it.kind, accountId = it.id))
                                            }
                                        },
                                        // Demo mail cannot hold an account: adding one starts from the welcome screen.
                                        onAddAccount = { if (env.accounts == null) setDemo(false) else push(AddProviderKey) },
                                    )
                                }
                            }
                            entry<AddProviderKey> {
                                AddProviderScreen(::back, { push(SignInKey(it)) }, { push(AddAccountKey(it)) })
                            }
                            entry<SignInKey> { key ->
                                SignInScreen(key.kind, ::back) { push(AddAccountKey(AccountKind.IMAP, gmail = true)) }
                            }
                            entry<AddAccountKey> { key ->
                                val manager = env.accounts
                                if (manager == null) {
                                    LaunchedEffect(Unit) { back() }
                                } else {
                                    AddAccountScreen(
                                        viewModel = viewModel(key = "$mode-form-$key") {
                                            AccountFormViewModel(
                                                manager, env.mail, env.messenger, env.scope, key.accountId,
                                                if (key.gmail) AccountForm.gmail() else AccountForm().withProtocol(key.kind),
                                            )
                                        },
                                        onBack = ::back,
                                        onDone = ::leaveAddFlow,
                                        onOpenFolders = { selectTab(tabKeys.indexOf(FoldersKey)) },
                                        secure = secureForms,
                                    )
                                }
                            }
                            entry<MoreKey> {
                                withBar(4) {
                                    MoreScreen(
                                        viewModel = viewModel(key = "$mode-settings") { SettingsViewModel(env.settings) },
                                        version = BuildConfig.VERSION_NAME,
                                        demo = env.mail.isDemo,
                                        onPrivacy = { push(PrivacyKey) },
                                        onLicences = { push(LicencesKey) },
                                        onNotifications = onNotificationSettings,
                                    )
                                }
                            }
                            entry<PrivacyKey> { PrivacyScreen(::back) }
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
private fun listViewModel(env: AppEnv, mode: String, query: MailboxQuery): MailListViewModel =
    viewModel(key = "$mode-list-$query") { MailListViewModel(query, env.mail, env.clock, env.messenger, env.scope) }

@Composable
private fun Message(
    env: AppEnv,
    mode: String,
    id: String,
    onBack: () -> Unit,
    push: (NavKey) -> Unit,
    onOpen: (String) -> Unit = { push(MessageKey(it)) },
) {
    MessageScreen(
        viewModel = viewModel(key = "$mode-message-$id") {
            MessageViewModel(id, env.mail, env.clock, env.messenger, env.scope, env.renderer, env.attachments)
        },
        onBack = onBack,
        onReply = { push(ComposeKey(ComposeMode.REPLY, it)) },
        onReplyAll = { push(ComposeKey(ComposeMode.REPLY_ALL, it)) },
        onForward = { push(ComposeKey(ComposeMode.FORWARD, it)) },
        onOpenMessage = onOpen,
        demo = env.mail.isDemo,
    )
}

/** On a wide window a tapped message opens beside its list; otherwise on its own screen. */
@Composable
private fun ListAndDetail(
    env: AppEnv,
    mode: String,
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
                    key(id) {
                        Message(env, mode, id, { selected = null }, push) { selected = it }
                    }
                }
            }
        }
    }
}
