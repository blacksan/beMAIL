package com.bemail.app

import android.app.Application
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.unit.Density
import androidx.navigation3.runtime.NavKey
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.model.Address
import com.bemail.core.model.CalendarConflict
import com.bemail.core.model.CalendarStatus
import com.bemail.core.model.EditScope
import com.bemail.core.testing.InMemoryDraftRepository
import com.bemail.core.testing.InMemorySettingsRepository
import com.bemail.core.testing.SampleCalendarRepository
import com.bemail.core.testing.SampleMailRepository
import com.bemail.feature.message.RenderedMail
import com.github.takahirom.roborazzi.captureRoboImage
import java.time.Clock
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private val NAIROBI: ZoneId = ZoneId.of("Africa/Nairobi")

/** The calendar on the real screens, and its pictures. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "en-rGB-w411dp-h891dp-420dpi", application = Application::class)
class CalendarScreenTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    // Tuesday morning, as in the design.
    private val today = LocalDate.of(2026, 12, 29)
    private val calendar = SampleCalendarRepository(today, NAIROBI)

    private fun show(
        vararg stack: NavKey,
        dark: Boolean = true,
        fontScale: Float = 1f,
        repository: SampleCalendarRepository = calendar,
    ) {
        val clock = Clock.fixed(Instant.parse("2026-12-29T05:20:00Z"), NAIROBI)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
        val drafts = InMemoryDraftRepository()
        val env = AppEnv(
            SampleMailRepository(clock, scope, drafts), drafts, InMemorySettingsRepository(), clock, Messenger(), scope,
            NoFiles, NoAccounts,
            attachments = null,
            renderer = { html, _, _ -> RenderedMail(html, false) },
            updates = FakeUpdates(),
            calendar = repository,
            zone = MutableStateFlow(NAIROBI),
        )
        compose.setContent {
            val density = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(density.density, fontScale)) {
                AppTheme(darkTheme = dark) { BeMailRoot(env, stack.toList(), false, secureForms = false) }
            }
        }
        compose.waitForIdle()
    }

    private fun picture(name: String) {
        compose.waitForIdle()
        compose.onRoot().captureRoboImage("build/screenshots/$name.png")
    }

    private fun tapText(text: String) {
        compose.onNodeWithText(text).performClick()
        compose.waitForIdle()
    }

    private fun tap(description: String, substring: Boolean = false) {
        compose.onNodeWithContentDescription(description, substring = substring).performClick()
        compose.waitForIdle()
    }

    @Test
    fun calendarDark() {
        show(InboxKey, CalendarKey)
        compose.onNodeWithText("December 2026").assertIsDisplayed()
        compose.onNodeWithText("Tuesday 29").assertIsDisplayed()
        compose.onNodeWithText("Team stand-up").assertIsDisplayed()
        picture("calendar_dark")
    }

    @Test
    fun calendarLight() {
        show(InboxKey, CalendarKey, dark = false)
        picture("calendar_light")
    }

    @Test
    fun theMonthShrinksToAWeekAndBack() {
        show(InboxKey, CalendarKey)
        tap("Show one week")
        compose.onNodeWithTag("weekGrid").assertIsDisplayed()
        compose.onNodeWithContentDescription("15 December 2026", substring = true).assertDoesNotExist()
        picture("calendar_week")
        compose.onNodeWithTag("weekGrid").performTouchInput { swipeLeft() }
        compose.waitForIdle()
        compose.onNodeWithText("Tuesday 5").assertIsDisplayed()
        compose.onNodeWithText("January 2027").assertIsDisplayed()
        tap("Show the whole month")
        compose.onNodeWithTag("monthGrid").assertIsDisplayed()
    }

    @Test
    fun choosingADayShowsItsAgenda() {
        show(InboxKey, CalendarKey)
        tap("30 December 2026", substring = true)
        compose.onNodeWithText("Wednesday 30").assertIsDisplayed()
        compose.onNodeWithText("Budget planning").assertIsDisplayed()
        compose.onNodeWithText("Team stand-up").assertDoesNotExist()
        tap("Today")
        compose.onNodeWithText("Team stand-up").assertIsDisplayed()
    }

    @Test
    fun swipingSidewaysChangesTheMonth() {
        show(InboxKey, CalendarKey)
        compose.onNodeWithTag("monthGrid").performTouchInput { swipeLeft() }
        compose.waitForIdle()
        compose.onNodeWithText("January 2027").assertIsDisplayed()
        compose.onNodeWithText("Friday 1").assertIsDisplayed()
    }

    @Test
    fun aConflictIsOfferedAboveTheAgenda() {
        calendar.conflictList += CalendarConflict(
            7, "work", 2, "Rollout review", "It was changed on the server too.", calendar.events.getValue(2).draft,
        )
        show(InboxKey, CalendarKey)
        tapText("1 change was not saved")
        picture("calendar_conflict")
        tapText("Use mine")
        // It repeats, and the conflict does not say how much of it was changed.
        tapText("All of them")
        assertEquals(listOf(EditScope.ALL), calendar.saved.map { it.second })
        assertTrue(calendar.conflictList.isEmpty())
    }

    @Test
    fun noCalendarFound() {
        val none = SampleCalendarRepository(today, NAIROBI, emptyList(), emptyList())
        show(InboxKey, CalendarKey, repository = none)
        compose.onNodeWithText("No calendar found").assertIsDisplayed()
        compose.onNodeWithText("Look again").assertIsDisplayed()
        picture("calendar_none")
        tapText("Enter its address")
        compose.onNodeWithText("Calendars").assertIsDisplayed()
    }

    @Test
    fun aWrongPasswordIsSaid() {
        val locked = SampleCalendarRepository(today, NAIROBI, emptyList(), emptyList())
        locked.statuses["work"] = CalendarStatus.NeedsPassword
        show(InboxKey, CalendarKey, repository = locked)
        compose.onNodeWithText("Update the password").assertIsDisplayed()
    }

    @Test
    fun eventPage() {
        show(InboxKey, CalendarKey)
        tapText("Rollout review")
        compose.onNodeWithText("11:00 to 12:30").assertIsDisplayed()
        compose.onNodeWithText("15 minutes before").assertIsDisplayed()
        picture("event_dark")
    }

    @Test
    fun deletingARepeatingEventAsksWhichAndSaysWhoIsTold() {
        show(InboxKey, CalendarKey, EventKey(2, 0))
        tap("Delete")
        compose.onNodeWithText("The people invited get an email.").assertIsDisplayed()
        compose.onNodeWithText("All of them").assertIsDisplayed()
        tapText("Only this one")
        assertEquals(EditScope.THIS, calendar.deleted.single().third)
        compose.onNodeWithText("December 2026").assertIsDisplayed()
    }

    @Test
    fun deletingAMeetingThatWasSentOncePerTimeOffersThemAll() {
        calendar.events[4L] = calendar.events.getValue(4L).copy(organiser = Address("Carol", "carol@example.org"), related = listOf(5L))
        show(InboxKey, CalendarKey, EventKey(4, 0))
        tap("Delete")
        compose.onNodeWithText("Only this one").assertIsDisplayed()
        picture("event_delete_related")
        tapText("All 2 of them")
        assertEquals(setOf(4L, 5L), calendar.deleted.map { it.first }.toSet())
        compose.onNodeWithText("December 2026").assertIsDisplayed()
    }

    @Test
    fun editingARepeatingEventAsksWhichAndThenTellsThePeople() {
        show(InboxKey, CalendarKey, EventKey(2, 0))
        tapText("Edit")
        tapText("All of them")
        compose.onNodeWithText("Edit event").assertIsDisplayed()
        compose.onNodeWithContentDescription("Title").performTextInput("Big ")
        tap("Save")
        compose.onNodeWithText("The people invited get an email.").assertIsDisplayed()
        assertTrue(calendar.saved.isEmpty())
        // The dialog's button, not the one in the header.
        tapText("Save")
        assertEquals(EditScope.ALL, calendar.saved.single().second)
    }

    @Test
    fun newEvent() {
        show(InboxKey, CalendarKey)
        tapText("New event")
        tap("Save")
        compose.onNodeWithText("Enter a title").assertIsDisplayed()
        compose.onNodeWithContentDescription("Title").performTextInput("Site visit, Mombasa")
        compose.onNodeWithContentDescription("Place").performTextInput("Nyali exchange")
        picture("event_form_dark")
        tap("Save")
        val (draft, _) = calendar.saved.single()
        assertEquals("Site visit, Mombasa", draft.title)
        assertEquals("Nyali exchange", draft.location)
        compose.onNodeWithText("December 2026").assertIsDisplayed()
    }

    @Test
    fun leavingWithChangesAsksFirst() {
        show(InboxKey, CalendarKey, EditEventKey(day = "2026-12-30"))
        compose.onNodeWithContentDescription("Title").performTextInput("Half written")
        tap("Close")
        compose.onNodeWithText("Discard your changes?").assertIsDisplayed()
        tapText("Keep editing")
        compose.onNodeWithText("Half written").assertIsDisplayed()
        tap("Close")
        tapText("Discard")
        compose.onNodeWithText("December 2026").assertIsDisplayed()
        assertTrue(calendar.saved.isEmpty())
    }

    @Test
    fun calendarsPage() {
        show(InboxKey, MoreKey, CalendarsKey, dark = false)
        picture("calendars_light")
        compose.onNodeWithTag("calendarsList").performScrollToNode(hasText("Team calendar"))
        tapText("Team calendar")
        assertEquals(false, calendar.calendarList.first { it.name == "Team calendar" }.shown)
    }

    @Test
    fun moreHasTheCalendars() {
        show(InboxKey, MoreKey, dark = false)
        compose.onNodeWithText("3 shown · up to date").assertIsDisplayed()
        picture("more_calendar_light")
    }

    @Test
    @Config(qualifiers = "en-rGB-w360dp-h780dp-420dpi")
    fun calendarNarrowWithLargeText() {
        show(InboxKey, CalendarKey, fontScale = 1.3f)
        picture("calendar_360_font130")
    }

    @Test
    @Config(qualifiers = "en-rGB-w360dp-h780dp-420dpi")
    fun formNarrowWithLargeText() {
        show(InboxKey, CalendarKey, EditEventKey(day = "2026-12-30"), fontScale = 1.3f)
        picture("event_form_360_font130")
    }
}
