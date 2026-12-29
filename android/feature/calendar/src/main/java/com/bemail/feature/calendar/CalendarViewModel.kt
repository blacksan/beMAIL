package com.bemail.feature.calendar

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.CalendarRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.CalendarConflict
import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.CalendarStatus
import com.bemail.core.model.EditScope
import com.bemail.core.model.EventTime
import com.bemail.core.model.MailFailure
import com.bemail.core.model.Occurrence
import com.bemail.core.ui.reporting
import java.time.Clock
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.time.temporal.ChronoUnit
import java.time.temporal.WeekFields
import java.util.Locale
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The shortest and longest times the refresh indicator stays, as in the mail lists. */
internal const val MIN_REFRESH_MILLIS = 600L
internal const val MAX_REFRESH_MILLIS = 5_000L

/** How long the sync that opening the tab starts may take; nothing on screen waits for it. */
private const val OPEN_SYNC_MILLIS = 30_000L

/** How many days of agenda are read at a time, and how far it goes on. */
private const val SPAN = 92L
private const val MAX_SPAN = SPAN * 8

private const val DOTS = 3

data class AgendaRow(
    val eventId: Long,
    val occurrence: Long,
    /** The two lines of the time column. */
    val time: String,
    val timeEnd: String,
    val colour: Long,
    val title: String,
    val subtitle: String,
    val repeating: Boolean,
    val cancelled: Boolean,
)

data class AgendaDay(val date: LocalDate, val rows: List<AgendaRow>)

/** What the screen is, apart from the events in it. */
sealed interface CalendarContent {
    data object Loading : CalendarContent
    data object Events : CalendarContent
    data object Looking : CalendarContent
    data object NoneFound : CalendarContent
    data object TurnedOff : CalendarContent
    data object Offline : CalendarContent
    data class NeedsPassword(val accountId: String) : CalendarContent
    data class Failed(val text: String) : CalendarContent
}

data class CalendarNotice(val accountId: String, val title: String, val text: String, val needsPassword: Boolean)

data class CalendarUiState(
    val content: CalendarContent = CalendarContent.Loading,
    val today: LocalDate,
    val chosen: LocalDate,
    val firstDayOfWeek: DayOfWeek,
    /** For each day, the colours of its first events. */
    val marks: Map<LocalDate, List<Long>> = emptyMap(),
    val days: List<AgendaDay> = emptyList(),
    val notices: List<CalendarNotice> = emptyList(),
    val conflicts: List<CalendarConflict> = emptyList(),
    val refreshing: Boolean = false,
    val canCreate: Boolean = false,
    /** Whether the agenda can be read further. */
    val more: Boolean = false,
)

private data class Range(val chosen: LocalDate, val span: Long)

private data class Who(val id: String, val name: String)

/** The days an occurrence shows on, from [from] to before [until]. */
internal fun daysOf(o: Occurrence, from: LocalDate, until: LocalDate): Sequence<LocalDate> =
    generateSequence(maxOf(o.firstDay, from)) { it.plusDays(1) }.takeWhile { it <= o.lastDay && it < until }

internal fun agendaRow(o: Occurrence, day: LocalDate, zone: ZoneId, calendar: CalendarInfo?): AgendaRow {
    val start = o.start.atZone(zone)
    val end = o.end.atZone(zone)
    val startsHere = o.firstDay == day
    val endsHere = o.lastDay == day
    val (time, timeEnd) = when {
        o.allDay || (!startsHere && !endsHere) -> "All" to "day"
        !startsHere -> "Until" to timeText(end)
        !endsHere -> "From" to timeText(start)
        else -> timeText(start) to timeText(end)
    }
    val states = listOfNotNull(
        "Cancelled".takeIf { o.cancelled },
        "Tentative".takeIf { o.tentative },
        "Not yet sent".takeIf { o.pending },
    )
    val where = o.location.ifBlank { calendar?.name.orEmpty() }
    return AgendaRow(
        o.eventId, o.occurrence, time, timeEnd, calendar?.colour ?: 0xFF808080,
        o.title.ifBlank { "(no title)" },
        (listOf(where) + states).filter { it.isNotBlank() }.joinToString(" · "),
        o.repeating, o.cancelled,
    )
}

/** All-day events first, then by start. */
internal fun dayOrder(day: LocalDate): Comparator<Occurrence> =
    compareBy<Occurrence> { !(it.allDay || (it.firstDay < day && it.lastDay > day)) }.thenBy { it.start }.thenBy { it.title }

internal fun contentFor(calendars: List<CalendarInfo>, statuses: Map<String, CalendarStatus>): CalendarContent {
    if (calendars.isNotEmpty()) return CalendarContent.Events
    val password = statuses.entries.firstOrNull { it.value is CalendarStatus.NeedsPassword }
    val failed = statuses.values.filterIsInstance<CalendarStatus.Failed>().firstOrNull()
    return when {
        password != null -> CalendarContent.NeedsPassword(password.key)
        failed != null -> CalendarContent.Failed(failed.text)
        statuses.values.any { it is CalendarStatus.New } -> CalendarContent.Looking
        statuses.values.any { it is CalendarStatus.Offline } -> CalendarContent.Offline
        statuses.isNotEmpty() && statuses.values.all { it is CalendarStatus.Off } -> CalendarContent.TurnedOff
        else -> CalendarContent.NoneFound
    }
}

private fun notices(accounts: List<Who>, statuses: Map<String, CalendarStatus>) = accounts.mapNotNull { account ->
    when (val status = statuses[account.id]) {
        is CalendarStatus.NeedsPassword ->
            CalendarNotice(account.id, "${account.name} needs attention", "The calendar did not accept the password.", true)
        is CalendarStatus.Offline ->
            CalendarNotice(account.id, "${account.name} is offline", "Showing the events on this phone.", false)
        is CalendarStatus.Failed -> CalendarNotice(account.id, "${account.name}: calendar problem", status.text, false)
        else -> null
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class CalendarViewModel(
    private val repository: CalendarRepository,
    mail: MailRepository,
    private val clock: Clock,
    private val zone: StateFlow<ZoneId>,
    private val messenger: Messenger,
    private val firstDayOfWeek: DayOfWeek = WeekFields.of(Locale.getDefault()).firstDayOfWeek,
) : ViewModel() {
    private fun today() = clock.instant().atZone(zone.value).toLocalDate()

    private val range = MutableStateFlow(Range(today(), SPAN))
    private val refreshing = MutableStateFlow(false)

    /** Moved on when the screen comes back, as "today" may have changed. */
    private val ticks = MutableStateFlow(today())

    private val accounts = mail.observeAccounts().map { list -> list.map { Who(it.id, it.name) } }.distinctUntilChanged()

    private val loaded = combine(range, zone, repository.observeChanges(), accounts, ticks) { range, zone, _, accounts, today ->
        Request(range, zone, accounts, today)
    }.mapLatest { request ->
        try {
            load(request)
        } catch (e: MailFailure) {
            // What was on screen stays.
            messenger.show(e.message)
            null
        }
    }.filterNotNull()

    val state: StateFlow<CalendarUiState> = combine(loaded, range, refreshing) { loaded, range, refreshing ->
        // The chosen day moves at once; its events follow.
        loaded.copy(chosen = range.chosen, refreshing = refreshing)
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), CalendarUiState(today = today(), chosen = today(), firstDayOfWeek = firstDayOfWeek))

    private class Request(val range: Range, val zone: ZoneId, val accounts: List<Who>, val today: LocalDate)

    private suspend fun load(request: Request): CalendarUiState {
        val (chosen, span) = request.range
        val calendars = repository.calendars()
        val statuses = request.accounts.associate { it.id to repository.status(it.id) }
        val month = YearMonth.from(chosen)
        // The grid needs the months beside this one, for swiping; the agenda the days from the chosen one.
        val from = minOf(monthGrid(month.minusMonths(1), firstDayOfWeek).first(), chosen)
        val agendaEnd = chosen.plusDays(span)
        val until = maxOf(monthGrid(month.plusMonths(1), firstDayOfWeek).last().plusDays(1), agendaEnd)
        val found = repository.occurrences(from, until, request.zone)
        val byDay = sortedMapOf<LocalDate, MutableList<Occurrence>>()
        found.forEach { o -> daysOf(o, from, until).forEach { byDay.getOrPut(it) { mutableListOf() }.add(o) } }
        val byId = calendars.associateBy { it.id }
        val marks = byDay.mapValues { (day, list) ->
            list.sortedWith(dayOrder(day)).take(DOTS).map { byId[it.calendarId]?.colour ?: 0xFF808080 }
        }
        val days = buildList {
            if (chosen !in byDay) add(AgendaDay(chosen, emptyList()))
            byDay.forEach { (day, list) ->
                if (day >= chosen && day < agendaEnd) {
                    add(AgendaDay(day, list.sortedWith(dayOrder(day)).map { agendaRow(it, day, request.zone, byId[it.calendarId]) }))
                }
            }
        }.sortedBy { it.date }
        return CalendarUiState(
            content = contentFor(calendars, statuses),
            today = request.today,
            chosen = chosen,
            firstDayOfWeek = firstDayOfWeek,
            marks = marks,
            days = days,
            notices = if (calendars.isEmpty()) emptyList() else notices(request.accounts, statuses),
            conflicts = repository.conflicts(),
            canCreate = calendars.any { it.writable },
            more = ChronoUnit.DAYS.between(chosen, agendaEnd) < MAX_SPAN,
        )
    }

    init {
        // Looks again for calendars not found before, too. Failures show in the accounts' states.
        viewModelScope.launch {
            try {
                repository.refresh(OPEN_SYNC_MILLIS)
            } catch (e: MailFailure) {
                // Nothing to add.
            }
        }
    }

    fun tick() {
        ticks.value = today()
    }

    fun choose(day: LocalDate) {
        if (day != range.value.chosen) range.value = Range(day, SPAN)
    }

    fun chooseToday() {
        tick()
        choose(today())
    }

    /** A swipe to another month: today if it is in it, otherwise its first day. */
    fun showMonth(month: YearMonth) {
        if (YearMonth.from(range.value.chosen) == month) return
        choose(if (YearMonth.from(today()) == month) today() else month.atDay(1))
    }

    /** A swipe to another week keeps the day of the week. */
    fun showWeek(start: LocalDate) {
        val chosen = range.value.chosen
        choose(start.plusDays(ChronoUnit.DAYS.between(weekStart(chosen, firstDayOfWeek), chosen)))
    }

    fun loadMore() {
        range.update { if (it.span < MAX_SPAN) it.copy(span = it.span + SPAN) else it }
    }

    fun refresh() {
        if (refreshing.value) return
        refreshing.value = true
        viewModelScope.launch {
            try {
                val shortest = launch { delay(MIN_REFRESH_MILLIS) }
                val sync = async {
                    try {
                        repository.refresh(MAX_REFRESH_MILLIS)
                    } catch (e: MailFailure) {
                        messenger.show(e.message)
                    }
                }
                // The limit holds whatever the sync is waiting for.
                withTimeoutOrNull(MAX_REFRESH_MILLIS) { sync.await() }
                shortest.join()
            } finally {
                refreshing.value = false
            }
        }
    }

    fun keepServers(conflict: CalendarConflict) {
        viewModelScope.reporting(messenger) { repository.dismissConflict(conflict.id) }
    }

    /**
     * Puts the user's change again, over the server's version. [scope] matters only for a
     * repeating event; the conflict does not say which the user had chosen, so it is asked.
     */
    fun useMine(conflict: CalendarConflict, scope: EditScope = EditScope.ALL) {
        viewModelScope.reporting(messenger) {
            val mine = conflict.mine
            val event = conflict.eventId
            if (mine != null) {
                repository.save(mine, scope)
            } else if (event != null) {
                repository.delete(event, 0, EditScope.ALL)
            }
            repository.dismissConflict(conflict.id)
        }
    }

    /** When the user's version of a conflict was, in words. */
    fun mineText(conflict: CalendarConflict): String {
        val mine = conflict.mine ?: return "You had deleted it."
        val today = today()
        val time = when (val t = mine.time) {
            is EventTime.AllDay -> shortDate(t.first, today)
            is EventTime.Timed -> {
                val start = t.start.atZone(zone.value)
                briefTime(start.toLocalDate(), start.hour * 60 + start.minute, today)
            }
        }
        return "Yours: ${mine.title}, $time"
    }
}
