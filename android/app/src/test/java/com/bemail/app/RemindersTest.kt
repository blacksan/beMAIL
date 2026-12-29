package com.bemail.app

import android.Manifest
import android.app.AlarmManager
import android.app.Application
import android.app.NotificationManager
import com.bemail.core.model.EventDraft
import com.bemail.core.model.EventTime
import com.bemail.core.testing.SAMPLE_WORK_CALENDAR
import com.bemail.core.testing.SampleCalendarRepository
import com.bemail.core.testing.SampleEvent
import java.time.Clock
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class RemindersTest {
    private val context = RuntimeEnvironment.getApplication()
    private val now = Instant.parse("2026-12-29T08:00:00Z")

    private fun event(id: Long, title: String, start: Instant) = SampleEvent(
        EventDraft(
            id, 0, SAMPLE_WORK_CALENDAR, title, "Room 4", "",
            EventTime.Timed(start, start.plusSeconds(3600), "UTC"), reminders = listOf(15),
        ),
    )

    private fun reminders(vararg events: SampleEvent) = Reminders(
        context, SampleCalendarRepository(LocalDate.of(2026, 12, 29), ZoneOffset.UTC, events.toList()),
        Clock.fixed(now, ZoneOffset.UTC),
    ) { ZoneOffset.UTC }

    private val shown get() = shadowOf(context.getSystemService(NotificationManager::class.java)).allNotifications

    private val alarms get() = shadowOf(context.getSystemService(AlarmManager::class.java)).scheduledAlarms

    @Before
    fun allow() = shadowOf(context).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)

    @Test
    fun whatIsDueRingsOnceAndTheNextIsSet() {
        val reminders = reminders(
            event(1, "Soon", now.plusSeconds(600)),
            event(2, "Over", now.minusSeconds(3600)),
            event(3, "Later", now.plusSeconds(7200)),
        )
        runBlocking {
            reminders.sync()
            reminders.sync()
        }
        assertEquals(listOf("Soon"), shown.map { it.extras.getCharSequence("android.title").toString() })
        val alarm = alarms.single()
        // Due in 105 minutes; woken in steps towards that.
        val due = now.plusSeconds(6300)
        assertTrue(alarm.triggerAtTime < due.toEpochMilli())
        assertTrue(alarm.triggerAtTime > now.toEpochMilli())
    }

    @Test
    fun nothingToRemindOfLeavesNoAlarm() {
        runBlocking { reminders(event(1, "Over", now.minusSeconds(3600))).sync() }
        assertTrue(shown.isEmpty())
        assertNull(alarms.firstOrNull())
    }

    @Test
    fun stepsNeverOvershoot() {
        var at = now
        val due = now.plus(Duration.ofDays(3))
        var steps = 0
        while (at < due) {
            val next = wakeAt(due, at)
            // Android may deliver late by three quarters of the wait.
            val latest = next.plusMillis(Duration.between(at, next).toMillis() * 3 / 4)
            if (Duration.between(at, due) > Duration.ofMinutes(1)) assertTrue(latest <= due)
            at = next
            steps++
        }
        assertEquals(due, at)
        assertTrue(steps < 20)
    }
}
