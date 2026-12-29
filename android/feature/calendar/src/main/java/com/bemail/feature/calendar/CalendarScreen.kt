package com.bemail.feature.calendar

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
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
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.model.RepeatKind
import com.bemail.core.model.EditScope
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.ScreenFab
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.component.ButtonTone
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import java.time.LocalDate
import kotlinx.coroutines.flow.distinctUntilChanged

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun CalendarScreen(
    viewModel: CalendarViewModel,
    onOpenEvent: (eventId: Long, occurrence: Long) -> Unit,
    onNewEvent: (day: LocalDate) -> Unit,
    onCalendars: () -> Unit,
    onUpdatePassword: (accountId: String) -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    var week by rememberSaveable { mutableStateOf(false) }
    var reviewing by rememberSaveable { mutableStateOf(false) }
    LifecycleResumeEffect(viewModel) {
        viewModel.tick()
        onPauseOrDispose {}
    }
    // Choosing a day brings the grid and that day's events to the top; coming back to the screen does not.
    var shownDay by rememberSaveable { mutableLongStateOf(state.chosen.toEpochDay()) }
    LaunchedEffect(state.chosen) {
        if (shownDay != state.chosen.toEpochDay()) {
            shownDay = state.chosen.toEpochDay()
            listState.animateScrollToItem(0)
        }
    }
    LaunchedEffect(viewModel, listState) {
        snapshotFlow {
            val info = listState.layoutInfo
            val last = info.visibleItemsInfo.lastOrNull()?.index ?: 0
            // Near the end, after scrolling there.
            (listState.firstVisibleItemIndex > 0 && last >= info.totalItemsCount - 3) to info.totalItemsCount
        }.distinctUntilChanged().collect { (nearEnd, _) -> if (nearEnd) viewModel.loadMore() }
    }

    Box(Modifier.fillMaxSize()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = 72.dp,
            topBar = {
                PillTopBar(
                    title = monthTitle(state.chosen),
                    subtitle = chosenSubtitle(state.chosen),
                    navigation = { TintedIcon(BeIcons.Calendar, MaterialTheme.colorScheme.primary, size = 52.dp, iconSize = 28.dp) },
                    action = { PillIconButton(BeIcons.Calendar, "Today", viewModel::chooseToday, iconSize = 26.dp) },
                )
            },
        ) { padding ->
            val pull = rememberPullToRefreshState()
            var pulls by remember { mutableIntStateOf(0) }
            LaunchedEffect(pull, state.refreshing, pulls) {
                if (!state.refreshing) pull.animateToHidden()
            }
            val indicatorShown by remember(pull) { derivedStateOf { pull.distanceFraction > 0f } }
            val indicator = if (state.refreshing || indicatorShown) {
                Modifier.testTag("refreshIndicator").semantics { contentDescription = "Checking the calendar" }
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
                LazyColumn(Modifier.fillMaxSize().testTag("agenda"), state = listState, contentPadding = padding) {
                    if (state.content == CalendarContent.Events) {
                        item(key = "grid") {
                            MonthCard(state, week, { week = it }, viewModel::choose, viewModel::showMonth, viewModel::showWeek)
                        }
                        if (state.conflicts.isNotEmpty()) {
                            item(key = "conflicts") { ConflictCard(state.conflicts.size) { reviewing = true } }
                        }
                        items(state.notices, key = { "notice-${it.accountId}" }) { notice ->
                            AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp)) {
                                CardRow(
                                    title = notice.title,
                                    subtitle = notice.text,
                                    onClick = { if (notice.needsPassword) onUpdatePassword(notice.accountId) else onCalendars() },
                                    leading = {
                                        val scheme = MaterialTheme.colorScheme
                                        TintedIcon(
                                            if (notice.needsPassword) BeIcons.Lock else BeIcons.Cloud,
                                            if (notice.needsPassword) scheme.error else scheme.primary,
                                        )
                                    },
                                )
                            }
                        }
                        items(state.days, key = { "day-${it.date}" }) { day ->
                            Day(day, state.today, onOpenEvent)
                        }
                    } else {
                        item(key = "none") { NoCalendar(state.content, viewModel::refresh, onCalendars, onUpdatePassword) }
                    }
                }
            }
        }
        if (state.canCreate) ScreenFab("New event", LineIcons.Plus) { onNewEvent(state.chosen) }
    }

    val conflict = state.conflicts.firstOrNull()
    var asking by rememberSaveable { mutableStateOf(false) }
    val mine = conflict?.mine
    if (asking && conflict != null && mine != null) {
        ScopeDialog(
            "Use yours for a repeating event", "",
            onDismiss = { asking = false },
            onChosen = {
                asking = false
                viewModel.useMine(conflict, it)
            },
        )
    } else if (reviewing && conflict != null) {
        AlertDialog(
            onDismissRequest = { reviewing = false },
            title = { Text(conflict.title.ifBlank { "An event" }) },
            text = { Text("${conflict.text}\n\n${viewModel.mineText(conflict)}") },
            confirmButton = {
                if (conflict.mine != null || conflict.eventId != null) {
                    TextButton(
                        onClick = {
                            val repeats = mine != null && mine.eventId != null && mine.repeat.kind != RepeatKind.NEVER
                            if (repeats) asking = true else viewModel.useMine(conflict)
                        },
                    ) {
                        Text(if (conflict.mine != null) "Use mine" else "Delete it anyway")
                    }
                }
            },
            dismissButton = { TextButton(onClick = { viewModel.keepServers(conflict) }) { Text("Keep the server's") } },
        )
    }
}

@Composable
private fun ConflictCard(count: Int, onClick: () -> Unit) {
    AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp)) {
        CardRow(
            title = if (count == 1) "1 change was not saved" else "$count changes were not saved",
            subtitle = "The event had also changed on the server. Choose which to keep.",
            onClick = onClick,
            leading = { TintedIcon(BeIcons.About, MaterialTheme.colorScheme.error) },
        )
    }
}

@Composable
private fun Day(day: AgendaDay, today: LocalDate, onOpenEvent: (Long, Long) -> Unit) {
    Column {
        SectionLabel(dayHeading(day.date, today))
        AppCard(Modifier.padding(horizontal = 16.dp)) {
            if (day.rows.isEmpty()) {
                Text(
                    "No events",
                    Modifier.padding(16.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            day.rows.forEachIndexed { i, row ->
                if (i > 0) RowDivider()
                EventRow(row) { onOpenEvent(row.eventId, row.occurrence) }
            }
        }
    }
}

@Composable
private fun EventRow(row: AgendaRow, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val fontScale = LocalDensity.current.fontScale
    val struck = if (row.cancelled) TextDecoration.LineThrough else TextDecoration.None
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClick = onClick)
            .height(IntrinsicSize.Min)
            .heightIn(min = 48.dp)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.widthIn(min = 44.dp * fontScale.coerceAtLeast(1f))) {
            Text(row.time, style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold), color = scheme.onSurface)
            Text(row.timeEnd, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
        }
        Box(Modifier.width(4.dp).fillMaxHeight().background(Color(row.colour), CircleShape))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(row.title, style = MaterialTheme.typography.titleSmall.copy(textDecoration = struck), color = scheme.onSurface)
            if (row.subtitle.isNotEmpty()) {
                Text(row.subtitle, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
            }
        }
        if (row.repeating) Icon(BeIcons.Sync, contentDescription = "Repeats", Modifier.size(17.dp), tint = scheme.onSurfaceVariant)
    }
}

/** When there is no calendar to show: what is wrong, and what can be done about it. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun NoCalendar(
    content: CalendarContent,
    onLookAgain: () -> Unit,
    onCalendars: () -> Unit,
    onUpdatePassword: (String) -> Unit,
) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        @Composable
        fun say(title: String, message: String) = EmptyState(BeIcons.Calendar, title, message)

        @Composable
        fun button(label: String, onClick: () -> Unit, tone: ButtonTone = ButtonTone.Primary) =
            PillButton(label, onClick, Modifier.fillMaxWidth().padding(top = 8.dp), tone = tone)

        when (content) {
            CalendarContent.Loading, CalendarContent.Events -> Unit
            CalendarContent.Looking -> {
                say("Looking for your calendar", "beMAIL looks for a calendar on the mail server.")
                LoadingIndicator()
            }
            CalendarContent.NoneFound -> {
                say("No calendar found", "beMAIL looks for a calendar on the mail server.")
                button("Look again", onLookAgain)
                button("Enter its address", onCalendars, ButtonTone.Tonal)
            }
            CalendarContent.TurnedOff -> {
                say("The calendar is off", "Turn it on for an account under Calendars.")
                button("Calendars", onCalendars)
            }
            CalendarContent.Offline -> {
                say("Offline", "The server can't be reached. beMAIL will look for your calendar again.")
                button("Try again", onLookAgain)
            }
            is CalendarContent.NeedsPassword -> {
                say("Password needed", "The calendar did not accept the account's password.")
                button("Update the password", { onUpdatePassword(content.accountId) })
                button("Look again", onLookAgain, ButtonTone.Tonal)
            }
            is CalendarContent.Failed -> {
                say("The calendar could not be read", content.text)
                button("Try again", onLookAgain)
                button("Calendars", onCalendars, ButtonTone.Tonal)
            }
        }
    }
}
