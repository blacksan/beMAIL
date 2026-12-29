package com.bemail.feature.calendar

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.ButtonTone
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.CalendarStatus

@Composable
fun CalendarsScreen(viewModel: CalendarsViewModel, onBack: () -> Unit, onUpdatePassword: (accountId: String) -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    HidingTopBarScaffold(
        listState = listState,
        modifier = Modifier.imePadding(),
        topBar = { PillTopBar("Calendars", navigation = { PillIconButton(LineIcons.Back, "Back", onBack) }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize().testTag("calendarsList"), state = listState, contentPadding = padding) {
            items(state.accounts, key = { it.accountId }) { account -> Account(account, viewModel, onUpdatePassword) }
        }
    }
}

@Composable
private fun Account(account: AccountCalendars, viewModel: CalendarsViewModel, onUpdatePassword: (String) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val on = account.status != CalendarStatus.Off
    Column {
        SectionLabel(account.name)
        AppCard(Modifier.padding(horizontal = 16.dp)) {
            SwitchLine("Calendar for ${account.email}", on) { viewModel.setEnabled(account.accountId, it) }
            if (on) {
                Text(
                    account.statusText,
                    Modifier.padding(start = 16.dp, end = 16.dp, bottom = 10.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (account.status is CalendarStatus.Failed || account.status == CalendarStatus.NeedsPassword) {
                        scheme.error
                    } else {
                        scheme.onSurfaceVariant
                    },
                )
                account.calendars.forEach { calendar ->
                    RowDivider()
                    CalendarRows(calendar, viewModel)
                }
                RowDivider()
                Address(account, viewModel, onUpdatePassword)
            }
        }
    }
}

@Composable
private fun CalendarRows(calendar: CalendarInfo, viewModel: CalendarsViewModel) {
    val scheme = MaterialTheme.colorScheme
    Column {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp)
                .toggleable(value = calendar.shown, role = Role.Switch) { viewModel.setShown(calendar.id, it) }
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(Modifier.size(14.dp).background(Color(calendar.colour), CircleShape))
            Column(Modifier.weight(1f)) {
                Text(calendar.name, style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
                if (!calendar.writable) Text("Read only", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
            }
            Switch(checked = calendar.shown, onCheckedChange = null)
        }
        if (calendar.writable) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp)
                    .selectable(selected = calendar.isDefault, role = Role.RadioButton) { viewModel.setDefault(calendar.id) }
                    .padding(start = 42.dp, end = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                RadioButton(selected = calendar.isDefault, onClick = null)
                Text("Default for new events", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun Address(account: AccountCalendars, viewModel: CalendarsViewModel, onUpdatePassword: (String) -> Unit) {
    var typed by rememberSaveable(account.accountId, account.address) { mutableStateOf(account.address) }
    var wrong by rememberSaveable(account.accountId) { mutableStateOf(false) }
    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (account.status == CalendarStatus.NeedsPassword) {
            PillButton("Update the password", { onUpdatePassword(account.accountId) }, Modifier.fillMaxWidth())
        }
        Field(
            "Calendar address (only if it is not found)",
            typed,
            {
                typed = it
                wrong = false
            },
            error = "Enter an address that starts with https://".takeIf { wrong },
            keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
        )
        if (typed.trim() != account.address) {
            PillButton(
                if (typed.isBlank()) "Find it on the server" else "Use this address",
                {
                    if (typed.isBlank()) {
                        viewModel.setAddress(account.accountId, null)
                    } else {
                        val url = calendarAddress(typed)
                        if (url == null) wrong = true else viewModel.setAddress(account.accountId, url)
                    }
                },
                Modifier.fillMaxWidth(),
            )
        }
        PillButton("Look again", viewModel::lookAgain, Modifier.fillMaxWidth(), tone = ButtonTone.Tonal, height = 48.dp)
    }
}
