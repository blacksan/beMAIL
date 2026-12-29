package com.bemail.feature.calendar

import androidx.compose.ui.platform.LocalConfiguration
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillChip
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.component.fieldBorder
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.designsystem.theme.FieldShape
import com.bemail.core.model.RepeatKind
import java.time.DayOfWeek
import java.time.format.TextStyle
import java.time.temporal.WeekFields

private enum class Picking { START_DAY, START_TIME, END_DAY, END_TIME, UNTIL }

@Composable
fun EditScreen(viewModel: EditViewModel, isNew: Boolean, onClose: () -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    LaunchedEffect(state.done) { if (state.done) onClose() }
    var leaving by rememberSaveable { mutableStateOf(false) }
    var picking by rememberSaveable { mutableStateOf<Picking?>(null) }
    var choosingCalendar by rememberSaveable { mutableStateOf(false) }
    BackHandler(enabled = state.dirty && !state.done) { leaving = true }
    val listState = rememberLazyListState()
    val form = state.form
    val scheme = MaterialTheme.colorScheme

    HidingTopBarScaffold(
        listState = listState,
        modifier = Modifier.imePadding(),
        pinned = true,
        topBar = {
            PillTopBar(
                if (isNew) "New event" else "Edit event",
                navigation = { PillIconButton(LineIcons.Close, "Close", { if (state.dirty) leaving = true else onClose() }) },
                action = {
                    PillIconButton(LineIcons.Check, "Save", { viewModel.save() }, container = scheme.primary, tint = scheme.onPrimary)
                },
            )
        },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            if (form == null) return@LazyColumn
            state.error?.let {
                item(key = "error") {
                    Text(it, Modifier.padding(horizontal = 24.dp, vertical = 8.dp), color = scheme.error, style = MaterialTheme.typography.bodyMedium)
                }
            }
            item(key = "what") {
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Field("Title", form.title, { v -> viewModel.edit { it.copy(title = v) } }, error = state.titleError)
                        Field("Place", form.location, { v -> viewModel.edit { it.copy(location = v) } })
                    }
                }
            }
            item(key = "when") {
                AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
                    SwitchLine("All day", form.allDay) { on -> viewModel.edit { it.withAllDay(on) } }
                    RowDivider()
                    Column(Modifier.padding(vertical = 6.dp)) {
                        WhenLine(
                            "Starts", shortDate(form.startDate, state.today), timeText(form.startMinute).takeUnless { form.allDay },
                            { picking = Picking.START_DAY }, { picking = Picking.START_TIME },
                        )
                        WhenLine(
                            "Ends", shortDate(form.endDate, state.today), timeText(form.endMinute).takeUnless { form.allDay },
                            { picking = Picking.END_DAY }, { picking = Picking.END_TIME },
                        )
                    }
                }
            }
            item(key = "repeat") {
                AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
                    if (!state.onlyThis) {
                        RepeatChoice(form, state, viewModel::edit) { picking = Picking.UNTIL }
                        RowDivider()
                    }
                    ReminderChoice(form) { minutes -> viewModel.edit { it.toggleReminder(minutes) } }
                }
            }
            item(key = "calendar") {
                val choice = state.choices.firstOrNull { it.calendar.id == form.calendarId }
                AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
                    CardRow(
                        title = choice?.calendar?.name ?: "Calendar",
                        subtitle = choice?.account ?: "Choose one",
                        onClick = if (state.existing) null else ({ choosingCalendar = true }),
                        leading = { TintedIcon(BeIcons.Calendar, scheme.primary) },
                    )
                    state.calendarError?.let {
                        Text(it, Modifier.padding(start = 16.dp, bottom = 12.dp), color = scheme.error, style = MaterialTheme.typography.labelMedium)
                    }
                }
            }
            item(key = "notes") {
                AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
                    Box(Modifier.padding(16.dp)) {
                        Field("Notes", form.notes, { v -> viewModel.edit { it.copy(notes = v) } }, lines = 4)
                    }
                }
            }
        }
    }

    if (form != null) {
        val close = { picking = null }
        when (picking) {
            Picking.START_DAY -> DateDialog(form.startDate, close) { d -> viewModel.edit { it.withStart(day = d) }; close() }
            Picking.END_DAY -> DateDialog(form.endDate, close) { d -> viewModel.edit { it.withEnd(day = d) }; close() }
            Picking.UNTIL -> DateDialog(form.untilDate ?: form.startDate.plusMonths(1), close) { d ->
                viewModel.edit { it.copy(until = maxOf(d, it.startDate).toString()) }
                close()
            }
            Picking.START_TIME -> TimeDialog(form.startMinute, close) { m -> viewModel.edit { it.withStart(minute = m) }; close() }
            Picking.END_TIME -> TimeDialog(form.endMinute, close) { m -> viewModel.edit { it.withEnd(minute = m) }; close() }
            null -> Unit
        }
    }
    if (choosingCalendar && form != null) {
        AlertDialog(
            onDismissRequest = { choosingCalendar = false },
            title = { Text("Calendar") },
            text = {
                Column {
                    state.choices.forEach { choice ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 52.dp)
                                .selectable(selected = choice.calendar.id == form.calendarId, role = Role.RadioButton) {
                                    viewModel.edit { it.copy(calendarId = choice.calendar.id) }
                                    choosingCalendar = false
                                },
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            RadioButton(selected = choice.calendar.id == form.calendarId, onClick = null)
                            Column {
                                Text(choice.calendar.name, style = MaterialTheme.typography.titleSmall)
                                Text(choice.account, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                            }
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { choosingCalendar = false }) { Text("Cancel") } },
        )
    }
    if (state.confirmNotify) {
        AlertDialog(
            onDismissRequest = viewModel::dismissConfirm,
            title = { Text("Save and tell them?") },
            text = { Text("The people invited get an email.") },
            confirmButton = { TextButton(onClick = { viewModel.save(confirmed = true) }) { Text("Save") } },
            dismissButton = { TextButton(onClick = viewModel::dismissConfirm) { Text("Cancel") } },
        )
    }
    if (leaving) {
        AlertDialog(
            onDismissRequest = { leaving = false },
            title = { Text("Discard your changes?") },
            confirmButton = {
                TextButton(onClick = {
                    leaving = false
                    onClose()
                }) { Text("Discard") }
            },
            dismissButton = { TextButton(onClick = { leaving = false }) { Text("Keep editing") } },
        )
    }
}

@Composable
internal fun Field(
    label: String,
    value: String,
    onValue: (String) -> Unit,
    error: String? = null,
    lines: Int = 1,
    keyboard: KeyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
) {
    val scheme = MaterialTheme.colorScheme
    var focused by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Text(label, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Medium), color = scheme.onSurfaceVariant)
        BasicTextField(
            value = value,
            onValueChange = onValue,
            singleLine = lines == 1,
            minLines = if (lines == 1) 1 else lines,
            textStyle = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Medium, color = scheme.onSurface),
            cursorBrush = SolidColor(scheme.primary),
            keyboardOptions = keyboard,
            modifier = Modifier
                .fillMaxWidth()
                .onFocusChanged { focused = it.isFocused }
                .semantics {
                    contentDescription = label
                    if (error != null) error(error)
                },
            decorationBox = { inner ->
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 50.dp)
                        .background(scheme.background, FieldShape)
                        .border(fieldBorder(focused, error != null), FieldShape)
                        .padding(horizontal = 14.dp, vertical = 12.dp),
                    contentAlignment = Alignment.CenterStart,
                ) { inner() }
            },
        )
        if (error != null) Text(error, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium, color = scheme.error)
    }
}

@Composable
internal fun SwitchLine(title: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).toggleable(value = on, role = Role.Switch, onValueChange = onChange)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
        Switch(checked = on, onCheckedChange = null)
    }
}

/** A value that opens its picker when tapped. */
@Composable
private fun ValueChip(value: String, description: String, onClick: () -> Unit) {
    Box(
        Modifier
            .minimumInteractiveComponentSize()
            .heightIn(min = 42.dp)
            .clip(CircleShape)
            .background(AppTheme.extended.tonal)
            .border(1.dp, MaterialTheme.colorScheme.outline, CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = "$description, $value" }
            .padding(horizontal = 16.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(value, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WhenLine(label: String, day: String, time: String?, onDay: () -> Unit, onTime: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.padding(end = 8.dp), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
        FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
            ValueChip(day, "$label on", onDay)
            if (time != null) ValueChip(time, "$label at", onTime)
        }
    }
}

private val kinds = mapOf(
    RepeatKind.NEVER to "Never",
    RepeatKind.DAILY to "Daily",
    RepeatKind.WEEKLY to "Weekly",
    RepeatKind.MONTHLY to "Monthly",
    RepeatKind.YEARLY to "Yearly",
)

private fun every(kind: RepeatKind, interval: Int): String {
    val unit = when (kind) {
        RepeatKind.DAILY -> "days"
        RepeatKind.WEEKLY -> "weeks"
        RepeatKind.MONTHLY -> "months"
        else -> "years"
    }
    return "Every $interval $unit"
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RepeatChoice(form: EditForm, state: EditUiState, edit: ((EditForm) -> EditForm) -> Unit, onUntil: () -> Unit) {
    val locale = LocalConfiguration.current.locales[0]
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text("Repeat", style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
        if (form.kind == RepeatKind.CUSTOM) {
            Text(state.repeatText, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface)
            Text("Set in another app; kept as it is.", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
            return@Column
        }
        var all by rememberSaveable { mutableStateOf(false) }
        val more = all || form.kind == RepeatKind.MONTHLY || form.kind == RepeatKind.YEARLY
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            kinds.forEach { (kind, label) ->
                if (more || (kind != RepeatKind.MONTHLY && kind != RepeatKind.YEARLY)) {
                    PillChip(label, form.kind == kind, { edit { it.withKind(kind) } })
                }
            }
            if (!more) PillChip("More", false, { all = true })
        }
        if (form.interval > 1 && form.kind != RepeatKind.NEVER) {
            Text(every(form.kind, form.interval), style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
        }
        if (form.kind == RepeatKind.WEEKLY) {
            val first = WeekFields.of(locale).firstDayOfWeek
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                repeat(7) { i ->
                    val day: DayOfWeek = first.plus(i.toLong())
                    PillChip(day.getDisplayName(TextStyle.SHORT, locale), day in form.repeatDays, { edit { it.toggleWeekday(day) } })
                }
            }
        }
        if (form.kind != RepeatKind.NEVER) {
            val until = form.untilDate
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillChip("No end", until == null, { edit { it.copy(until = null) } })
                PillChip(until?.let { "Until ${shortDate(it, state.today)}" } ?: "Until a date", until != null, onUntil)
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ReminderChoice(form: EditForm, onToggle: (Int) -> Unit) {
    val offered = if (form.allDay) {
        listOf(DAY_BEFORE_MORNING to "Day before, 09:00")
    } else {
        listOf(15 to "15 min", 60 to "1 hour", 1440 to "1 day")
    }
    // Whatever another app set stays visible.
    val others = form.reminders.filter { m -> offered.none { it.first == m } }.map { it to reminderLabel(it, form.allDay) }
    Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text("Remind me", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PillChip("None", form.reminders.isEmpty(), { form.reminders.forEach(onToggle) })
            (offered + others).forEach { (minutes, label) -> PillChip(label, minutes in form.reminders, { onToggle(minutes) }) }
        }
    }
}
