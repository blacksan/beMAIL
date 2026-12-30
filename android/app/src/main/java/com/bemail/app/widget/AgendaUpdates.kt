package com.bemail.app.widget

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.updateAll
import com.bemail.app.CalendarWake
import com.bemail.core.data.CalendarRepository
import com.bemail.core.data.SettingsRepository
import com.bemail.core.model.MailFailure
import com.bemail.core.model.ThemeMode
import com.bemail.feature.calendar.AgendaDay
import com.bemail.feature.calendar.nextTurn
import com.bemail.feature.calendar.upcoming
import java.time.Clock
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

private const val DAYS = 30L

/** The home screen has room for a few; the rest can be scrolled to. */
private const val MOST = 40

/** What the widget shows. */
data class Agenda(
    val today: LocalDate,
    val days: List<AgendaDay> = emptyList(),
    /** Said when there is nothing in [days]. */
    val nothing: String = "",
    /** Whether there is a calendar to add an event to. */
    val canAdd: Boolean = false,
    val theme: ThemeMode = ThemeMode.SYSTEM,
    val wallpaper: Boolean = false,
)

internal suspend fun agenda(calendar: CalendarRepository, settings: SettingsRepository, now: Instant, zone: ZoneId): Pair<Agenda, Instant> {
    val today = now.atZone(zone).toLocalDate()
    val look = settings.settings.first()
    val blank = Agenda(today, theme = look.themeMode, wallpaper = look.wallpaperColors)
    return try {
        val calendars = calendar.calendars()
        if (calendars.isEmpty()) {
            blank.copy(nothing = "No calendar yet. Open beMAIL to set it up.") to nextTurn(emptyList(), now, zone)
        } else {
            val until = today.plusDays(DAYS)
            val occurrences = calendar.occurrences(today, until, zone)
            blank.copy(
                days = upcoming(occurrences, calendars, now, zone, until, MOST),
                nothing = "Nothing in the next $DAYS days",
                canAdd = calendars.any { it.writable },
            ) to nextTurn(occurrences, now, zone)
        }
    } catch (e: MailFailure) {
        blank.copy(nothing = "Open beMAIL to see your calendar") to nextTurn(emptyList(), now, zone)
    }
}

/**
 * Keeps the widget right. It is drawn again when the calendar or the look changes, and by an alarm when an event ends or
 * a day begins. The alarm does not wake the phone: a sleeping one shows nothing. Without a widget none of this happens.
 */
class AgendaUpdates(
    private val context: Context,
    private val calendar: CalendarRepository,
    private val settings: SettingsRepository,
    private val clock: Clock,
) {
    private val lock = Mutex()
    private val current = MutableStateFlow<Agenda?>(null)

    /** Collected by the widget, which may still be running from its last update. */
    val agenda: StateFlow<Agenda?> = current.asStateFlow()

    private val alarm: PendingIntent
        get() = PendingIntent.getBroadcast(
            context, 1, Intent(context, CalendarWake::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    suspend fun load() = lock.withLock {
        val (agenda, turn) = agenda(calendar, settings, clock.instant(), ZoneId.systemDefault())
        current.value = agenda
        context.getSystemService(AlarmManager::class.java).set(AlarmManager.RTC, turn.toEpochMilli(), alarm)
    }

    suspend fun sync() {
        if (GlanceAppWidgetManager(context).getGlanceIds(AgendaWidget::class.java).isEmpty()) return
        load()
        AgendaWidget().updateAll(context)
    }

    fun stop() = context.getSystemService(AlarmManager::class.java).cancel(alarm)
}
