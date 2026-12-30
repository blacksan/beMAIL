package com.bemail.app

import android.app.Application
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.glance.appwidget.ExperimentalGlanceRemoteViewsApi
import androidx.glance.appwidget.GlanceRemoteViews
import com.bemail.app.widget.Agenda
import com.bemail.app.widget.AgendaContent
import com.bemail.app.widget.agenda
import com.bemail.core.model.ThemeMode
import com.bemail.core.testing.InMemorySettingsRepository
import com.bemail.core.testing.SampleCalendarRepository
import com.github.takahirom.roborazzi.captureRoboImage
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The home screen widget as Android draws it from what beMAIL hands over. */
@OptIn(ExperimentalGlanceRemoteViewsApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "en-rGB-w411dp-h891dp-420dpi", application = Application::class)
class AgendaWidgetTest {
    private val zone = ZoneId.of("Africa/Nairobi")
    private val today = LocalDate.of(2026, 12, 29)

    private fun sample(theme: ThemeMode): Agenda = runBlocking {
        agenda(SampleCalendarRepository(today, zone), InMemorySettingsRepository(), Instant.parse("2026-12-29T05:20:00Z"), zone)
            .first.copy(theme = theme)
    }

    private fun draw(name: String, agenda: Agenda, size: DpSize): List<String> {
        val activity = Robolectric.buildActivity(ComponentActivity::class.java).setup().get()
        val views = runBlocking { GlanceRemoteViews().compose(activity, size) { AgendaContent(agenda, still = true) }.remoteViews }
        val density = activity.resources.displayMetrics.density
        val parent = FrameLayout(activity)
        activity.setContentView(
            parent, ViewGroup.LayoutParams((size.width.value * density).toInt(), (size.height.value * density).toInt()),
        )
        parent.addView(views.apply(activity, parent))
        shadowOf(android.os.Looper.getMainLooper()).idle()
        parent.captureRoboImage("build/screenshots/$name.png")
        return texts(parent)
    }

    private fun texts(view: View): List<String> = when (view) {
        is TextView -> listOf(view.text.toString())
        is ViewGroup -> (0 until view.childCount).flatMap { texts(view.getChildAt(it)) }
        else -> emptyList()
    }

    @Test
    fun theComingEvents() {
        val dark = draw("widget_dark", sample(ThemeMode.DARK), DpSize(360.dp, 330.dp))
        assertTrue(dark.toString(), dark.containsAll(listOf("Tuesday", "29 December", "Today, 29 December", "Aisha on leave")))
        draw("widget_light", sample(ThemeMode.LIGHT), DpSize(360.dp, 330.dp))
        draw("widget_narrow", sample(ThemeMode.DARK), DpSize(170.dp, 200.dp))
    }

    @Test
    fun oneLineShowsTheNextEvent() {
        val agenda = sample(ThemeMode.DARK)
        val texts = draw("widget_line", agenda, DpSize(300.dp, 60.dp))
        // Not the leave that lasts all day.
        assertEquals(agenda.days.first().rows.first { it.timeEnd != "day" }.title, texts.first())
    }

    @Test
    fun saysThatThereIsNothing() {
        val texts = draw("widget_empty", Agenda(today, nothing = "Nothing in the next 30 days", canAdd = true), DpSize(300.dp, 180.dp))
        assertTrue(texts.toString(), "Nothing in the next 30 days" in texts)
    }
}
