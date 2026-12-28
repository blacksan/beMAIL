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
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.AppCard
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
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.SyncProgress
import com.bemail.core.ui.listTime
import java.time.Clock
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn

data class AccountLine(val account: Account, val status: String)

data class AccountsState(val accounts: List<AccountLine> = emptyList(), val progress: SyncProgress? = null, val checked: String = "")

class AccountsViewModel(repository: MailRepository, clock: Clock) : ViewModel() {
    val state = combine(
        repository.observeAccounts(),
        repository.observeMessages(MailboxQuery.AllInboxes),
        repository.observeSyncProgress(),
    ) { accounts, inbox, progress ->
        val lines = accounts.map { account ->
            val unread = inbox.count { it.accountId == account.id && it.unread }
            val status = when {
                account.kind == AccountKind.POP3 -> "On this phone · copy left on server"
                unread > 0 -> "Up to date · $unread unread"
                else -> "Up to date"
            }
            AccountLine(account, status)
        }
        AccountsState(lines, progress, "Last checked ${listTime(clock.instant(), clock.instant(), clock.zone)}")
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
                state.progress?.let { progress -> item(key = "progress") { Progress(progress) } }
                item(key = "accounts") {
                    SectionLabel("Your accounts")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        state.accounts.forEachIndexed { i, line ->
                            if (i > 0) RowDivider()
                            AccountRow(line) { onOpenAccount(line.account) }
                        }
                    }
                }
                item(key = "storage") {
                    SectionLabel("Storage")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                                Text("Mail on this phone", style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
                                Text("412 MB", style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
                            }
                            Bar(0.41f)
                            Text("Demo figures. Keeps the last 90 days offline", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                        }
                    }
                }
                item(key = "demo") {
                    Column(Modifier.fillMaxWidth().padding(20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Tag("Demo mail", scheme.secondary)
                        Text(
                            "These accounts are examples. Real mail arrives in the next version.",
                            Modifier.padding(top = 6.dp),
                            style = MaterialTheme.typography.bodySmall,
                            color = scheme.onSurfaceVariant,
                        )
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
private fun Progress(progress: SyncProgress) {
    val scheme = MaterialTheme.colorScheme
    AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Icon(LineIcons.Scallop, contentDescription = null, Modifier.size(60.dp), tint = scheme.primary)
                Column(Modifier.weight(1f)) {
                    Text(
                        "DOWNLOADING OVER ${progress.protocol.label} · DEMO",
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
            Bar(progress.done.toFloat() / progress.total)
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
    this.then(Modifier.clickable(onClickLabel = "Open folders", role = androidx.compose.ui.semantics.Role.Button, onClick = onClick))
