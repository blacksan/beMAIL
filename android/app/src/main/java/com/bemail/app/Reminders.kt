package com.bemail.app

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.content.edit
import com.bemail.core.data.CalendarRepository
import com.bemail.core.model.MailFailure
import com.bemail.core.model.Reminder
import java.time.Clock
import java.time.Duration
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

private const val PREFERENCES = "reminders"
private const val RUNG = "rung"

/** How far back a reminder that was missed (the phone was off) is still looked for. */
private val MISSED = Duration.ofDays(1)

/** How far ahead the next reminder is looked for; every run looks again. */
private val AHEAD = Duration.ofDays(400)

/** How long after its start a timed event's reminder is still worth ringing. */
private val LATE = Duration.ofMinutes(15)

private val CLOSE = Duration.ofMinutes(1)

/** Whether the event is so far gone that reminding of it would only confuse. */
internal fun isPast(reminder: Reminder, now: Instant): Boolean =
    if (reminder.allDay) {
        now >= maxOf(reminder.start.plus(Duration.ofDays(1)), reminder.at.plus(LATE))
    } else {
        now > maxOf(reminder.start, reminder.at).plus(LATE)
    }

/**
 * When to wake for a reminder due [at]. Android may deliver an inexact alarm late by up to three quarters of the time
 * it was set ahead, so a distant one is approached in steps, each of which cannot arrive after [at]; only the last,
 * under a minute, can.
 */
internal fun wakeAt(at: Instant, now: Instant): Instant {
    val wait = Duration.between(now, at)
    return if (wait <= CLOSE) at else now.plusMillis(wait.toMillis() * 4 / 7)
}

/**
 * Rings the calendar's reminders. Only one alarm is ever set, for the next one; whatever changes (the calendar, the
 * clock, a restart, an update) leads to [sync], which rings what is due and sets the alarm again. No exact-alarm
 * permission is asked for: a reminder is normally on time to within a minute, and Android may hold it back longer
 * when the phone has been idle or saves battery. After a force stop nothing rings until beMAIL runs again.
 */
class Reminders(
    private val context: Context,
    private val calendar: CalendarRepository,
    private val clock: Clock,
    private val zone: () -> ZoneId,
) {
    private val lock = Mutex()

    private val alarm: PendingIntent
        get() = PendingIntent.getBroadcast(
            context, 0, Intent(context, CalendarWake::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    suspend fun sync() = lock.withLock {
        val now = clock.instant()
        val zone = zone()
        val reminders = try {
            calendar.reminders(now.minus(MISSED), now.plus(AHEAD), zone)
        } catch (e: MailFailure) {
            // The alarm already set stays.
            return@withLock
        }
        ring(reminders.filter { it.at <= now && !isPast(it, now) }, reminders, now, zone)
        val manager = context.getSystemService(AlarmManager::class.java)
        val next = reminders.filter { it.at > now }.minOfOrNull { it.at }
        if (next == null) {
            manager.cancel(alarm)
        } else {
            manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, wakeAt(next, now).toEpochMilli(), alarm)
        }
    }

    private fun key(reminder: Reminder) = "${reminder.eventId}:${reminder.occurrence}:${reminder.at.epochSecond}"

    private fun ring(due: List<Reminder>, all: List<Reminder>, now: Instant, zone: ZoneId) {
        val store = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
        val rung = store.getStringSet(RUNG, emptySet()).orEmpty()
        val notifier = Notifier(context)
        val new = due.filter { key(it) !in rung && notifier.reminder(it, now, zone) }.map(::key)
        // Only those that could still come up again are remembered.
        val known = all.map(::key).toSet()
        val keep = rung.filter { it in known }.toSet() + new
        if (keep != rung) store.edit { putStringSet(RUNG, keep) }
    }
}

/** The alarms of the reminders and the widget, and what makes them need setting again: a restart, an update, a change of clock or zone. */
class CalendarWake : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val container = (context.applicationContext as BeMailApplication).container
        container.zone.value = ZoneId.systemDefault()
        val pending = goAsync()
        container.scope.launch {
            try {
                container.reminders.sync()
                container.agenda.sync()
            } finally {
                pending.finish()
            }
        }
    }
}
