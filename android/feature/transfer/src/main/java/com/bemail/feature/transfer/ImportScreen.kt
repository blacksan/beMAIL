package com.bemail.feature.transfer

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.NoteLine
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.Tag
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme

/** What a scanned code holds. Each account opens the ordinary form, filled in but for its password. */
@Composable
fun ImportScreen(viewModel: ImportViewModel, onBack: () -> Unit, onAdd: (Int) -> Unit, onDone: () -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    val success = AppTheme.extended.success
    val finished = state.lines.isNotEmpty() && state.left < state.lines.size
    Box(Modifier.fillMaxSize()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = if (finished) 80.dp else 0.dp,
            topBar = {
                PillTopBar(
                    "From another device",
                    subtitle = when {
                        state.lines.isEmpty() -> null
                        state.left == 0 -> "Everything is added"
                        else -> "${state.left} to add"
                    },
                    navigation = { PillIconButton(LineIcons.Back, "Back", onBack) },
                )
            },
        ) { padding ->
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
                state.problem?.let { item(key = "problem") { EmptyState(BeIcons.Spam, "This code cannot be used", it) } }
                if (state.lines.isNotEmpty()) {
                    item(key = "accounts") {
                        SectionLabel("Accounts")
                        AppCard(Modifier.padding(horizontal = 16.dp)) {
                            state.lines.forEachIndexed { i, line ->
                                if (i > 0) RowDivider()
                                CardRow(
                                    line.setup.label,
                                    if (line.setup.label == line.setup.email) line.setup.incoming.host else "${line.setup.email} · ${line.setup.incoming.host}",
                                    onClick = if (line.added) null else ({ onAdd(i) }),
                                    leading = {
                                        TintedIcon(if (line.added) BeIcons.Check else BeIcons.Mail, if (line.added) success else scheme.primary)
                                    },
                                    trailing = if (line.added) ({ Tag("Added", success) }) else null,
                                )
                            }
                        }
                    }
                    item(key = "note") {
                        NoteLine(
                            BeIcons.Lock, success,
                            "Tap an account and type its password. Check that its server names are yours: the password is sent to them.",
                        )
                    }
                }
                state.settings?.let {
                    item(key = "settings") {
                        SectionLabel("beMAIL itself")
                        AppCard(Modifier.padding(horizontal = 16.dp)) {
                            CardRow(
                                if (state.settingsUsed) "Same theme and check times" else "Use the same theme and check times",
                                if (state.settingsUsed) "Change them under More at any time" else "As on the other device",
                                onClick = if (state.settingsUsed) null else viewModel::useSettings,
                                leading = { TintedIcon(BeIcons.Settings, scheme.primary) },
                                trailing = if (state.settingsUsed) ({ Tag("Done", success) }) else null,
                            )
                        }
                    }
                }
            }
        }
        if (finished) {
            Box(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(scheme.background).navigationBarsPadding()
                    .padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 16.dp),
            ) {
                PillButton(if (state.left == 0) "Done" else "Finish without the rest", onDone, Modifier.fillMaxWidth(), icon = BeIcons.Check)
            }
        }
    }
}
