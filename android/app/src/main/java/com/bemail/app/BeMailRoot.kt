package com.bemail.app

import android.appwidget.AppWidgetManager
import android.content.ComponentName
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.navigation3.rememberViewModelStoreNavEntryDecorator
import androidx.navigation3.runtime.NavEntryDecorator
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.scene.Scene
import androidx.navigation3.ui.NavDisplay
import com.bemail.app.update.UpdateCard
import com.bemail.app.update.updateStatus
import com.bemail.app.widget.AgendaWidgetReceiver
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.FloatingNavBar
import com.bemail.core.designsystem.component.FloatingNavBarSpace
import com.bemail.core.designsystem.component.LocalBottomBarSpace
import com.bemail.core.designsystem.component.NavItem
import com.bemail.core.designsystem.component.SideRail
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.TransferCode
import com.bemail.feature.accounts.AccountForm
import com.bemail.feature.accounts.AccountFormViewModel
import com.bemail.feature.accounts.AccountsSection
import com.bemail.feature.accounts.AccountsViewModel
import com.bemail.feature.accounts.AddAccountScreen
import com.bemail.feature.accounts.AddProviderScreen
import com.bemail.feature.accounts.SignInScreen
import com.bemail.feature.calendar.CalendarScreen
import com.bemail.feature.calendar.CalendarViewModel
import com.bemail.feature.calendar.CalendarsScreen
import com.bemail.feature.calendar.CalendarsViewModel
import com.bemail.feature.calendar.EditArgs
import com.bemail.feature.calendar.EditScreen
import com.bemail.feature.calendar.EditViewModel
import com.bemail.feature.calendar.EventScreen
import com.bemail.feature.calendar.EventViewModel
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
import com.bemail.feature.message.mailColours
import com.bemail.feature.settings.MoreScreen
import com.bemail.feature.settings.SettingsViewModel
import com.bemail.feature.transfer.ImportScreen
import com.bemail.feature.transfer.ImportViewModel
import com.bemail.feature.transfer.ScanScreen
import com.bemail.feature.transfer.ShareScreen
import com.bemail.feature.transfer.ShareViewModel
import java.time.LocalDate
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

private val tabKeys: List<NavKey> = listOf(InboxKey, StarredKey, FoldersKey, CalendarKey, MoreKey)

private val tabItems = listOf(
    NavItem("Inbox", BeIcons.Inbox),
    NavItem("Starred", BeIcons.Star),
    NavItem("Folders", BeIcons.Folder),
    NavItem("Calendar", BeIcons.Calendar),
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
    /** The scanned code being worked through: it may hold more accounts than the first. */
    var importing by rememberSaveable { mutableStateOf<String?>(null) }
    // Adding the first account, or removing the last, starts the stack afresh.
    key(welcome) {
        val start = if (welcome) listOf(WelcomeKey) else initial + listOfNotNull(importing?.let(::ImportKey))
        Pages(env, start, welcome, requests, onNotificationSettings, secureForms) { importing = it }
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
    onImporting: (String?) -> Unit,
) {
    val backStack = rememberNavBackStack(*initial.toTypedArray())
    val update by env.updates.state.collectAsStateWithLifecycle()
    val snackbars = remember { SnackbarHostState() }
    /**
     * Whether the last move was from tab to tab. The bar then stays where it is and only its selection moves; for any
     * other page it belongs to the tab's page, to be covered and uncovered with it.
     */
    var betweenTabs by remember { mutableStateOf(false) }

    fun push(key: NavKey) {
        if (backStack.lastOrNull() == key) return
        betweenTabs = false
        backStack.add(key)
    }

    fun back() {
        if (backStack.lastOrNull() is ImportKey) onImporting(null)
        if (backStack.size < 2) return
        betweenTabs = backStack.takeLast(2).all { it in tabKeys }
        backStack.removeAt(backStack.lastIndex)
    }

    fun selectTab(index: Int) {
        val key = tabKeys[index]
        if (backStack.lastOrNull() == key) return
        onImporting(null)
        betweenTabs = backStack.lastOrNull() in tabKeys
        backStack.add(InboxKey)
        while (backStack.size > 1) backStack.removeAt(0)
        if (key != InboxKey) backStack.add(key)
    }

    fun leaveAddFlow() {
        while (backStack.size > 1 && addFlow(backStack.lastOrNull())) back()
    }

    fun leaveImport() {
        onImporting(null)
        while (backStack.size > 1 && (backStack.last() is ImportKey || backStack.last() is ScanKey || addFlow(backStack.last()))) back()
    }

    if (!welcome) {
        LaunchedEffect(requests) { requests.collect { if (it in tabKeys) selectTab(tabKeys.indexOf(it)) else push(it) } }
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

        val steadyBar = !rail && betweenTabs && backStack.lastOrNull() in tabKeys

        val withBar: @Composable (Int, @Composable () -> Unit) -> Unit = { index, content ->
            if (rail) {
                content()
            } else {
                Box(Modifier.fillMaxSize()) {
                    CompositionLocalProvider(LocalBottomBarSpace provides FloatingNavBarSpace, content = content)
                    if (!steadyBar) FloatingNavBar(tabItems, index, ::selectTab, Modifier.align(Alignment.BottomCenter))
                }
            }
        }

        Row(Modifier.fillMaxSize()) {
            if (rail) SideRail(tabItems, tabOf(backStack), ::selectTab)
            Box(Modifier.weight(1f).fillMaxHeight().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))) {
                    if (!rail && !welcome) {
                        // Always there, so that its selection has somewhere to move from; behind the pages when it is theirs.
                        FloatingNavBar(
                            tabItems,
                            tabOf(backStack),
                            { if (steadyBar) selectTab(it) },
                            Modifier.align(Alignment.BottomCenter).zIndex(if (steadyBar) 1f else -1f)
                                .then(if (steadyBar) Modifier else Modifier.clearAndSetSemantics {}),
                        )
                    }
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
                                WelcomeScreen(onAddAccount = { push(AddProviderKey) }, onScan = { push(ScanKey) })
                            }
                            entry<InboxKey> {
                                withBar(0) {
                                    ListAndDetail(env, twoPane, ::push) { selected, open ->
                                        InboxScreen(
                                            viewModel = listViewModel(env, MailboxQuery.AllInboxes),
                                            onOpenMessage = open,
                                            onCompose = { push(ComposeKey(ComposeMode.NEW)) },
                                            selectedId = selected,
                                            onEditAccount = { push(AddAccountKey(AccountKind.IMAP, accountId = it)) },
                                            banner = { UpdateCard(update, env.updates::advance) },
                                        )
                                    }
                                }
                            }
                            entry<StarredKey> {
                                withBar(1) {
                                    ListAndDetail(env, twoPane, ::push) { selected, open ->
                                        StarredScreen(listViewModel(env, MailboxQuery.Starred), open, selected)
                                    }
                                }
                            }
                            entry<FoldersKey> {
                                withBar(2) {
                                    FoldersScreen(
                                        viewModel = viewModel(key = "folders") {
                                            FoldersViewModel(env.mail, env.drafts, env.messenger, env.scope)
                                        },
                                        onOpenFolder = { push(FolderKey(it.id, it.name)) },
                                        onOpenDraft = { push(ComposeKey(ComposeMode.NEW, draftId = it.id)) },
                                    )
                                }
                            }
                            entry<FolderKey> { key ->
                                FolderScreen(
                                    viewModel = listViewModel(env, MailboxQuery.InFolder(key.folderId)),
                                    title = key.title,
                                    onBack = ::back,
                                    onOpenMessage = { push(MessageKey(it)) },
                                )
                            }
                            entry<MessageKey> { key -> Message(env, key.id, ::back, ::push) }
                            entry<ComposeKey> { key ->
                                val args = ComposeArgs(key.mode, key.messageId, key.draftId)
                                ComposeScreen(
                                    viewModel = viewModel(key = "compose-${args.id}") {
                                        ComposeViewModel(
                                            args, env.mail, env.drafts, env.staging, env.messenger,
                                            env.clock, env.scope,
                                            searchDirectory = { env.settings.settings.first().searchDirectory },
                                        )
                                    },
                                    mode = key.mode,
                                    onClose = ::back,
                                    onUndoSend = { push(ComposeKey(ComposeMode.NEW, draftId = it)) },
                                )
                            }
                            entry<CalendarKey> {
                                withBar(3) {
                                    CalendarScreen(
                                        viewModel = viewModel(key = "calendar") {
                                            CalendarViewModel(env.calendar, env.mail, env.clock, env.zone, env.messenger)
                                        },
                                        onOpenEvent = { event, occurrence -> push(EventKey(event, occurrence)) },
                                        onNewEvent = { push(EditEventKey(day = it.toString())) },
                                        onCalendars = { push(CalendarsKey) },
                                        onUpdatePassword = { push(AddAccountKey(AccountKind.IMAP, accountId = it)) },
                                    )
                                }
                            }
                            entry<EventKey> { key ->
                                EventScreen(
                                    viewModel = viewModel(key = "event-${key.eventId}-${key.occurrence}") {
                                        EventViewModel(
                                            key.eventId, key.occurrence, env.calendar, env.mail, env.clock, env.zone,
                                            env.messenger,
                                        )
                                    },
                                    onBack = ::back,
                                    onEdit = { push(EditEventKey(key.eventId, key.occurrence, it)) },
                                )
                            }
                            entry<EditEventKey> { key ->
                                val args = EditArgs(key.eventId, key.occurrence, key.scope, key.day?.let(LocalDate::parse))
                                EditScreen(
                                    viewModel = viewModel(key = "edit-$key") {
                                        EditViewModel(
                                            createSavedStateHandle(), args, env.calendar, env.mail, env.messenger,
                                            env.clock, env.zone,
                                        )
                                    },
                                    isNew = key.eventId == null,
                                    onClose = ::back,
                                )
                            }
                            entry<CalendarsKey> {
                                CalendarsScreen(
                                    viewModel = calendarsViewModel(env),
                                    onBack = ::back,
                                    onUpdatePassword = { push(AddAccountKey(AccountKind.IMAP, accountId = it)) },
                                )
                            }
                            entry<AddProviderKey> {
                                AddProviderScreen(::back, { push(SignInKey(it)) }, { push(AddAccountKey(it)) }, { push(ScanKey) })
                            }
                            entry<SignInKey> { key ->
                                SignInScreen(key.kind, ::back) { push(AddAccountKey(AccountKind.IMAP, gmail = true)) }
                            }
                            entry<AddAccountKey> { key ->
                                AddAccountScreen(
                                    viewModel = viewModel(key = "form-$key") {
                                        AccountFormViewModel(
                                            env.accounts, env.mail, env.messenger, env.scope, key.accountId,
                                            when {
                                                key.gmail -> AccountForm.gmail()
                                                else -> scanned(key)?.let(AccountForm::of) ?: AccountForm().withProtocol(key.kind)
                                            },
                                        )
                                    },
                                    onBack = ::back,
                                    onDone = ::leaveAddFlow,
                                    onOpenFolders = { selectTab(tabKeys.indexOf(FoldersKey)) },
                                    secure = secureForms,
                                )
                            }
                            entry<MoreKey> {
                                withBar(4) {
                                    val calendars by calendarsViewModel(env).state.collectAsStateWithLifecycle()
                                    MoreScreen(
                                        viewModel = viewModel(key = "settings") { SettingsViewModel(env.settings) },
                                        version = BuildConfig.VERSION_NAME,
                                        onNotifications = onNotificationSettings,
                                        updateStatus = updateStatus(update),
                                        onUpdate = env.updates::advance,
                                        calendarSummary = calendars.summary,
                                        onCalendars = { push(CalendarsKey) },
                                        onAddWidget = addWidget(),
                                        accounts = {
                                            AccountsSection(
                                                viewModel = viewModel(key = "accounts") {
                                                    AccountsViewModel(env.mail, env.clock, env.accounts)
                                                },
                                                onCheckMail = {
                                                    env.scope.launch { env.messenger.show(env.mail.refresh() ?: "Mail checked") }
                                                },
                                                onOpenAccount = { push(AddAccountKey(it.kind, accountId = it.id)) },
                                                onAddAccount = { push(AddProviderKey) },
                                                onShare = { push(ShareKey) },
                                            )
                                        },
                                    )
                                }
                            }
                            entry<ShareKey> {
                                ShareScreen(viewModel(key = "share") { ShareViewModel(env.mail, env.accounts, env.settings) }, ::back)
                            }
                            entry<ScanKey> {
                                ScanScreen(::back) { code ->
                                    // In place of the camera, so that going back does not start it again.
                                    if (backStack.lastOrNull() == ScanKey) backStack[backStack.lastIndex] = ImportKey(code)
                                }
                            }
                            entry<ImportKey> { key ->
                                LaunchedEffect(key) { onImporting(key.code) }
                                val model = viewModel(key = "import-${key.code}") { ImportViewModel(key.code, env.mail, env.settings) }
                                ImportScreen(
                                    model,
                                    onBack = ::back,
                                    onAdd = { i -> push(AddAccountKey(model.state.value.lines[i].setup.kind, code = key.code, position = i)) },
                                    onDone = ::leaveImport,
                                )
                            }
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

/** The account of a scanned code that [key] stands for. */
private fun scanned(key: AddAccountKey): AccountSetup? =
    (key.code?.let(TransferCode::decode) as? TransferCode.Result.Read)?.transfer?.accounts?.getOrNull(key.position)

@Composable
private fun calendarsViewModel(env: AppEnv): CalendarsViewModel = viewModel(key = "calendars") {
    CalendarsViewModel(env.calendar, env.mail, env.clock, env.zone, env.messenger, env.scope)
}

@Composable
private fun listViewModel(env: AppEnv, query: MailboxQuery): MailListViewModel =
    viewModel(key = "list-$query") { MailListViewModel(query, env.mail, env.clock, env.messenger, env.scope) }

@Composable
private fun Message(
    env: AppEnv,
    id: String,
    onBack: () -> Unit,
    push: (NavKey) -> Unit,
    onOpen: (String) -> Unit = { push(MessageKey(it)) },
) {
    val colours = mailColours()
    MessageScreen(
        viewModel = viewModel(key = "message-$id") {
            MessageViewModel(id, env.mail, env.clock, env.messenger, env.scope, env.renderer, env.attachments, colours)
        },
        onBack = onBack,
        onReply = { push(ComposeKey(ComposeMode.REPLY, it)) },
        onReplyAll = { push(ComposeKey(ComposeMode.REPLY_ALL, it)) },
        onForward = { push(ComposeKey(ComposeMode.FORWARD, it)) },
        onOpenMessage = onOpen,
    )
}

/** On a wide window a tapped message opens beside its list; otherwise on its own screen. */
@Composable
private fun ListAndDetail(
    env: AppEnv,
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
                        Message(env, id, { selected = null }, push) { selected = it }
                    }
                }
            }
        }
    }
}

/** Asks the home screen to take the calendar's widget; null where it cannot be asked. */
@Composable
private fun addWidget(): (() -> Unit)? {
    val context = LocalContext.current
    val manager = remember(context) { AppWidgetManager.getInstance(context)?.takeIf { it.isRequestPinAppWidgetSupported } }
        ?: return null
    return { manager.requestPinAppWidget(ComponentName(context, AgendaWidgetReceiver::class.java), null, null) }
}
