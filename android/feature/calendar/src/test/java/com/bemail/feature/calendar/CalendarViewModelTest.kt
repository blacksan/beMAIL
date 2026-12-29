package com.bemail.feature.calendar

import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.CalendarStatus
import com.bemail.core.testing.InMemoryDraftRepository
import com.bemail.core.testing.SampleCalendarRepository
import com.bemail.core.testing.SampleMailRepository
import java.time.Clock
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

private val NAIROBI = ZoneId.of("Africa/Nairobi")

@OptIn(ExperimentalCoroutinesApi::class)
class CalendarViewModelTest {
    private val dispatcher = UnconfinedTestDispatcher()
    private val today = LocalDate.of(2026, 12, 29)
    private val clock = Clock.fixed(Instant.parse("2026-12-29T05:20:00Z"), NAIROBI)
    private val zone = MutableStateFlow(NAIROBI)

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.model(repository: SampleCalendarRepository): CalendarViewModel {
        val mail = SampleMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        val model = CalendarViewModel(repository, mail, clock, zone, Messenger(), DayOfWeek.MONDAY)
        backgroundScope.launch(dispatcher) { model.state.collect() }
        return model
    }

    @Test
    fun theAgendaStartsAtTheChosenDayWithAllDayEventsFirst() = runTest(dispatcher) {
        val repository = SampleCalendarRepository(today, NAIROBI)
        val model = model(repository)
        val state = model.state.value
        assertEquals(CalendarContent.Events, state.content)
        assertEquals(today, state.days.first().date)
        assertEquals(listOf("Aisha on leave", "Team stand-up", "Rollout review"), state.days.first().rows.map { it.title })
        assertEquals("All" to "day", state.days.first().rows.first().let { it.time to it.timeEnd })
        assertEquals(3, state.marks.getValue(today).size)
        // Opening looks for news from the server.
        assertEquals(1, repository.refreshes)

        model.choose(today.plusDays(1))
        assertEquals(today.plusDays(1), model.state.value.days.first().date)
        assertEquals("Budget planning", model.state.value.days.first().rows.single().title)
    }

    @Test
    fun aDayWithoutEventsStillHeadsTheAgenda() = runTest(dispatcher) {
        val model = model(SampleCalendarRepository(today, NAIROBI))
        model.choose(today.plusDays(20))
        val days = model.state.value.days
        assertEquals(today.plusDays(20), days.first().date)
        assertEquals(emptyList<AgendaRow>(), days.first().rows)
    }

    @Test
    fun swipingChoosesTodayOrTheFirstDayAndKeepsTheWeekday() = runTest(dispatcher) {
        val model = model(SampleCalendarRepository(today, NAIROBI))
        model.showMonth(YearMonth.of(2027, 1))
        assertEquals(LocalDate.of(2027, 1, 1), model.state.value.chosen)
        model.showMonth(YearMonth.of(2026, 12))
        assertEquals(today, model.state.value.chosen)
        model.showWeek(LocalDate.of(2027, 1, 4))
        assertEquals(LocalDate.of(2027, 1, 5), model.state.value.chosen)
    }

    @Test
    fun anotherZoneMovesTheEvents() = runTest(dispatcher) {
        val model = model(SampleCalendarRepository(today, NAIROBI))
        zone.value = ZoneId.of("Europe/London")
        val standUp = model.state.value.days.first().rows.first { it.title == "Team stand-up" }
        assertEquals("06:00", standUp.time)
    }

    @Test
    fun withoutCalendarsTheAccountsSayWhy() {
        fun content(vararg statuses: CalendarStatus) =
            contentFor(emptyList(), statuses.mapIndexed { i, s -> "$i" to s }.toMap())
        assertEquals(CalendarContent.NoneFound, content(CalendarStatus.NotFound, CalendarStatus.Off))
        assertEquals(CalendarContent.TurnedOff, content(CalendarStatus.Off))
        assertEquals(CalendarContent.Looking, content(CalendarStatus.NotFound, CalendarStatus.New))
        assertEquals(CalendarContent.NeedsPassword("1"), content(CalendarStatus.New, CalendarStatus.NeedsPassword))
        assertEquals(CalendarContent.Failed("broken"), content(CalendarStatus.Failed("broken")))
        assertEquals(CalendarContent.Offline, content(CalendarStatus.Offline(Instant.EPOCH)))
    }

    @Test
    fun theSummaryCountsWhatIsShown() {
        val repository = SampleCalendarRepository(today, NAIROBI)
        assertEquals("3 shown · up to date", calendarSummary(repository.calendarList, listOf(CalendarStatus.NotFound)))
        assertEquals("None found", calendarSummary(emptyList(), listOf(CalendarStatus.NotFound)))
        assertEquals("Offline", calendarSummary(emptyList(), listOf(CalendarStatus.Offline(Instant.EPOCH))))
    }
}
