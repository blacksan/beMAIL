package com.bemail.feature.calendar

import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.OdinEasing
import com.bemail.core.designsystem.theme.AppTheme
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.TextStyle
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

private const val SHRINK_MS = 250

/** A downward or upward fling that decides the size whatever the distance. */
private const val FLING = 400f

/**
 * The month, or one week of it: swiped sideways for the next, and shrunk or grown with the handle, by drag or tap.
 */
@Composable
internal fun MonthCard(
    state: CalendarUiState,
    week: Boolean,
    onWeek: (Boolean) -> Unit,
    onChoose: (LocalDate) -> Unit,
    onMonth: (YearMonth) -> Unit,
    onShowWeek: (LocalDate) -> Unit,
    modifier: Modifier = Modifier,
) {
    val locale = LocalConfiguration.current.locales[0]
    val density = LocalDensity.current
    // Taller with large text, so that the number and its dots still fit.
    val rowHeight = 46.dp + 24.dp * (density.fontScale - 1f).coerceIn(0f, 1f)
    val first = state.firstDayOfWeek
    /** 0 is the month, 1 one week. */
    val shrunk = remember { Animatable(if (week) 1f else 0f) }
    LaunchedEffect(week) { shrunk.animateTo(if (week) 1f else 0f, tween(SHRINK_MS, easing = OdinEasing)) }
    val scope = rememberCoroutineScope()

    AppCard(modifier.padding(horizontal = 16.dp)) {
        Column(Modifier.padding(start = 10.dp, end = 10.dp, top = 12.dp)) {
            Row(Modifier.fillMaxWidth().padding(bottom = 2.dp).clearAndSetSemantics {}) {
                repeat(7) {
                    Text(
                        first.plus(it.toLong()).getDisplayName(TextStyle.NARROW_STANDALONE, locale),
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                    )
                }
            }
            val rows = monthGrid(YearMonth.from(state.chosen), first).size / 7
            val full by animateDpAsState(rowHeight * rows, tween(SHRINK_MS, easing = OdinEasing), label = "rows")
            val height = full - (full - rowHeight) * shrunk.value
            if (week && shrunk.value == 1f) {
                WeekPager(state, rowHeight, onChoose, onShowWeek)
            } else {
                MonthPager(state, rowHeight, height, { shrunk.value }, onChoose, onMonth)
            }
            val travel = with(density) { (rowHeight * (rows - 1)).toPx() }
            val drag = rememberDraggableState { delta ->
                scope.launch { shrunk.snapTo((shrunk.value - delta / travel).coerceIn(0f, 1f)) }
            }
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(24.dp)
                    .draggable(
                        drag,
                        Orientation.Vertical,
                        onDragStopped = { velocity ->
                            val toWeek = when {
                                velocity < -FLING -> true
                                velocity > FLING -> false
                                else -> shrunk.value > 0.5f
                            }
                            if (toWeek != week) onWeek(toWeek)
                            shrunk.animateTo(if (toWeek) 1f else 0f, tween(SHRINK_MS, easing = OdinEasing))
                        },
                    )
                    .clickable(role = Role.Button) { onWeek(!week) }
                    .semantics { contentDescription = if (week) "Show the whole month" else "Show one week" },
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.size(34.dp, 4.dp).background(MaterialTheme.colorScheme.outline.copy(alpha = 0.6f), CircleShape))
            }
        }
    }
}

/** Keeps a pager on [target], and reports the page a swipe ends on. */
@Composable
private fun Follow(pager: PagerState, target: Int, onSwiped: (Int) -> Unit) {
    val current by rememberUpdatedState(target)
    val report by rememberUpdatedState(onSwiped)
    val swiped = remember { mutableStateOf(false) }
    LaunchedEffect(pager) {
        pager.interactionSource.interactions.collect { if (it is DragInteraction.Start) swiped.value = true }
    }
    LaunchedEffect(pager, target) {
        swiped.value = false
        if (pager.currentPage != target) {
            if (abs(pager.currentPage - target) > 1) pager.scrollToPage(target) else pager.animateScrollToPage(target)
        }
    }
    LaunchedEffect(pager) {
        snapshotFlow { pager.settledPage }.drop(1).collect { if (swiped.value && it != current) report(it) }
    }
}

@Composable
private fun MonthPager(
    state: CalendarUiState,
    rowHeight: Dp,
    height: Dp,
    shrunk: () -> Float,
    onChoose: (LocalDate) -> Unit,
    onMonth: (YearMonth) -> Unit,
) {
    val target = Pages.ofMonth(YearMonth.from(state.chosen))
    val pager = rememberPagerState(target) { Pages.MONTHS }
    Follow(pager, target) { onMonth(Pages.month(it)) }
    HorizontalPager(
        pager,
        Modifier.fillMaxWidth().height(height).clipToBounds().testTag("monthGrid"),
        verticalAlignment = Alignment.Top,
        key = { it },
    ) { page ->
        val month = Pages.month(page)
        val days = monthGrid(month, state.firstDayOfWeek)
        // While shrinking, the chosen day's week moves to the top.
        val chosenRow = (days.indexOf(state.chosen) / 7).coerceAtLeast(0)
        Column(
            Modifier
                .fillMaxWidth()
                .wrapContentHeight(Alignment.Top, unbounded = true)
                .offset { androidx.compose.ui.unit.IntOffset(0, -(rowHeight.toPx() * chosenRow * shrunk()).roundToInt()) },
        ) {
            days.chunked(7).forEach { week -> Week(week, state, rowHeight, month, onChoose) }
        }
    }
}

@Composable
private fun WeekPager(state: CalendarUiState, rowHeight: Dp, onChoose: (LocalDate) -> Unit, onShowWeek: (LocalDate) -> Unit) {
    val first = state.firstDayOfWeek
    val target = Pages.ofWeek(state.chosen, first)
    val pager = rememberPagerState(target) { Pages.WEEKS }
    Follow(pager, target) { onShowWeek(Pages.week(it, first)) }
    HorizontalPager(pager, Modifier.fillMaxWidth().height(rowHeight).testTag("weekGrid"), key = { it }) { page ->
        val start = Pages.week(page, first)
        Week(List(7) { start.plusDays(it.toLong()) }, state, rowHeight, YearMonth.from(state.chosen), onChoose)
    }
}

@Composable
private fun Week(days: List<LocalDate>, state: CalendarUiState, height: Dp, month: YearMonth, onChoose: (LocalDate) -> Unit) {
    Row(Modifier.fillMaxWidth().height(height), horizontalArrangement = Arrangement.Center) {
        days.forEach { day ->
            Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                DayCell(
                    day,
                    chosen = day == state.chosen,
                    today = day == state.today,
                    outside = YearMonth.from(day) != month,
                    marks = state.marks[day].orEmpty(),
                    height = height - 2.dp,
                ) { onChoose(day) }
            }
        }
    }
}

@Composable
private fun DayCell(
    day: LocalDate,
    chosen: Boolean,
    today: Boolean,
    outside: Boolean,
    marks: List<Long>,
    height: Dp,
    onClick: () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val x = AppTheme.extended
    val shape = RoundedCornerShape(15.dp)
    val colour = when {
        chosen -> x.onSelected
        outside -> scheme.onSurfaceVariant.copy(alpha = 0.5f)
        today -> scheme.primary
        else -> scheme.onSurface
    }
    var description = fullDate(day)
    if (today) description += ", today"
    if (marks.isNotEmpty()) description += ", has events"
    Column(
        Modifier
            .widthIn(max = 42.dp)
            .fillMaxWidth()
            .height(height)
            .clip(shape)
            .background(if (chosen) x.selected else Color.Transparent)
            .then(if (today && !chosen) Modifier.border(1.5.dp, scheme.primary, shape) else Modifier)
            .selectable(selected = chosen, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = description },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            day.dayOfMonth.toString(),
            Modifier.clearAndSetSemantics {},
            style = MaterialTheme.typography.titleSmall.copy(
                fontWeight = if (chosen || today) FontWeight.Bold else FontWeight.Medium,
                lineHeight = 18.sp,
            ),
            color = colour,
            maxLines = 1,
        )
        Row(Modifier.height(8.dp).padding(top = 3.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            // The neighbouring months show no dots.
            if (!outside || chosen) {
                marks.forEach { Box(Modifier.size(5.dp).background(if (chosen) x.onSelected else Color(it), CircleShape)) }
            }
        }
    }
}
