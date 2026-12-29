package com.bemail.feature.accounts

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.AccountManager
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.ScreenFab
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.Tag
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.model.Account
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountStatus
import com.bemail.core.model.MailFailure
import com.bemail.core.ui.fileSize
import com.bemail.core.ui.listTime
import com.bemail.core.ui.statusText
import java.time.Clock
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn

data class AccountLine(val account: Account, val status: String)

data class AccountsState(
    val accounts: List<AccountLine> = emptyList(),
    /** The first account that is downloading, with how far it is. */
    val downloading: Pair<Account, AccountStatus.Syncing>? = null,
    val checked: String = "",
    /** Bytes of mail on this phone; null when it could not be counted. */
    val storage: Long? = null,
)

class AccountsViewModel(repository: MailRepository, clock: Clock, manager: AccountManager) : ViewModel() {
    private val accounts = repository.observeAccounts()

    private val storage = accounts.map {
        try {
            manager.storageBytes()
        } catch (e: MailFailure) {
            null
        }
    }

    val state = combine(accounts, storage) { accounts, bytes ->
        val last = accounts.mapNotNull { (it.status as? AccountStatus.UpToDate)?.at }.maxOrNull()
        AccountsState(
            accounts = accounts.map { AccountLine(it, statusText(it, clock)) },
            downloading = accounts.firstNotNullOfOrNull { a -> (a.status as? AccountStatus.Syncing)?.let { a to it } },
            checked = last?.let { "Last checked ${listTime(it, clock.instant(), clock.zone)}" }.orEmpty(),
            storage = bytes,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), AccountsState())
}

private fun icon(account: Account): ImageVector = when (account.kind) {
    AccountKind.GMAIL -> BeIcons.Accounts
    AccountKind.OUTLOOK -> BeIcons.Case
    AccountKind.IMAP -> BeIcons.Compose
    AccountKind.POP3 -> BeIcons.Device
}

@Composable
fun AccountsScreen(
    viewModel: AccountsViewModel,
    onCheckMail: () -> Unit,
    onOpenAccount: (Account) -> Unit,
    onAddAccount: () -> Unit,
    onShare: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    Box(Modifier.fillMaxSize()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = 64.dp,
            topBar = {
                PillTopBar(
                    "Accounts",
                    subtitle = state.checked,
                    navigation = { TintedIcon(BeIcons.Mail, scheme.primary, size = 52.dp, iconSize = 28.dp) },
                    action = { PillIconButton(BeIcons.Sync, "Check mail now", onCheckMail) },
                )
            },
        ) { padding ->
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
                state.downloading?.let { (account, progress) -> item(key = "progress") { Progress(account, progress) } }
                item(key = "accounts") {
                    SectionLabel("Your accounts")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        state.accounts.forEachIndexed { i, line ->
                            if (i > 0) RowDivider()
                            AccountRow(line) { onOpenAccount(line.account) }
                        }
                    }
                }
                item(key = "share") {
                    SectionLabel("Another device")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        CardRow(
                            "Set up another device",
                            "Shows a code to scan there, without passwords",
                            onClick = onShare,
                            leading = { TintedIcon(BeIcons.Qr, scheme.primary) },
                        )
                    }
                }
                state.storage?.let { bytes ->
                    item(key = "storage") {
                        SectionLabel("Storage")
                        AppCard(Modifier.padding(horizontal = 16.dp)) {
                            Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                                Text("Mail on this phone", style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
                                Text(fileSize(bytes), style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
                            }
                        }
                    }
                }
            }
        }
        ScreenFab("Add account", BeIcons.Add, onAddAccount)
    }
}

@Composable
private fun Bar(fraction: Float) {
    LinearProgressIndicator(
        progress = { fraction },
        modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape),
        color = MaterialTheme.colorScheme.primary,
        trackColor = com.bemail.core.designsystem.theme.AppTheme.extended.tonal,
        gapSize = 0.dp,
        drawStopIndicator = {},
    )
}

@Composable
private fun Progress(account: Account, progress: AccountStatus.Syncing) {
    val scheme = MaterialTheme.colorScheme
    AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Icon(LineIcons.Scallop, contentDescription = null, Modifier.size(60.dp), tint = scheme.primary)
                Column(Modifier.weight(1f)) {
                    Text(
                        "DOWNLOADING ${account.name.uppercase()}",
                        style = MaterialTheme.typography.labelSmall,
                        color = scheme.onSurfaceVariant,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            "${progress.done}",
                            Modifier.alignByBaseline(),
                            style = MaterialTheme.typography.headlineLarge.copy(fontSize = 28.sp),
                            color = scheme.onSurface,
                        )
                        Text(
                            "of ${progress.total} messages",
                            Modifier.alignByBaseline(),
                            style = MaterialTheme.typography.bodySmall,
                            color = scheme.onSurfaceVariant,
                        )
                    }
                }
            }
            Bar(if (progress.total > 0) progress.done.toFloat() / progress.total else 0f)
        }
    }
}

@Composable
private fun AccountRow(line: AccountLine, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val color: Color = if (line.account.kind == AccountKind.POP3) scheme.secondary else scheme.primary
    Row(
        Modifier
            .fillMaxWidth()
            .clickableRow(onClick)
            .padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        TintedIcon(icon(line.account), color)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    line.account.name,
                    Modifier.weight(1f, fill = false),
                    style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.SemiBold),
                    color = scheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Tag(line.account.kind.label, color)
            }
            Text(line.account.email, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(line.status, style = MaterialTheme.typography.bodySmall.copy(fontSize = 12.sp), color = scheme.onSurfaceVariant)
        }
        Icon(LineIcons.Chevron, contentDescription = null, Modifier.size(22.dp), tint = scheme.onSurfaceVariant)
    }
}

private fun Modifier.clickableRow(onClick: () -> Unit): Modifier =
    this.then(Modifier.clickable(onClickLabel = "Open account", role = androidx.compose.ui.semantics.Role.Button, onClick = onClick))
