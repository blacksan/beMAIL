package com.bemail.app

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.bemail.core.model.Account
import com.bemail.core.model.MessageSummary
import com.bemail.core.model.Reminder
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

const val ACTION_OPEN_MESSAGE = "com.bemail.app.OPEN_MESSAGE"
const val EXTRA_MESSAGE_ID = "message"
const val ACTION_OPEN_EVENT = "com.bemail.app.OPEN_EVENT"
const val EXTRA_EVENT_ID = "event"
const val EXTRA_OCCURRENCE = "occurrence"
const val ACTION_OPEN_CALENDAR = "com.bemail.app.OPEN_CALENDAR"
const val ACTION_NEW_EVENT = "com.bemail.app.NEW_EVENT"

private const val CHANNEL_PREFIX = "account-"
private const val PROBLEMS = "problems"
private const val UPDATES = "updates"
private const val CALENDAR = "calendar"

/** New mail notifications, in one category for each account. */
class Notifier(private val context: Context) {
    private val manager = NotificationManagerCompat.from(context)

    private fun allowed(): Boolean =
        (Build.VERSION.SDK_INT < 33 || context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) &&
            manager.areNotificationsEnabled()

    /** A channel for every account, and none left over for removed ones. */
    fun channels(accounts: List<Account>) {
        val wanted = accounts.map { account ->
            NotificationChannel(CHANNEL_PREFIX + account.id, account.email, NotificationManager.IMPORTANCE_DEFAULT)
                .also { it.description = "New mail for ${account.name}" }
        }
        manager.createNotificationChannels(wanted)
        val ids = wanted.map { it.id }.toSet()
        manager.notificationChannels.map { it.id }.filter { it.startsWith(CHANNEL_PREFIX) && it !in ids }
            .forEach(manager::deleteNotificationChannel)
    }

    private fun open(messageId: String?): PendingIntent {
        val intent = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        if (messageId != null) intent.setAction(ACTION_OPEN_MESSAGE).putExtra(EXTRA_MESSAGE_ID, messageId)
        return PendingIntent.getActivity(
            context,
            messageId?.hashCode() ?: 0,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    @SuppressLint("MissingPermission")
    fun newMail(account: Account, message: MessageSummary) {
        if (!allowed()) return
        val notification = NotificationCompat.Builder(context, CHANNEL_PREFIX + account.id)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(message.from.name.ifBlank { message.from.email })
            .setContentText(message.subject)
            .setSubText(account.name)
            .setCategory(NotificationCompat.CATEGORY_EMAIL)
            // A locked screen says only that there is mail.
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setContentIntent(open(message.id))
            .setAutoCancel(true)
            .build()
        manager.notify(account.id, message.id.hashCode(), notification)
    }

    /** Rings for an event; false if the phone does not let beMAIL show notifications. */
    @SuppressLint("MissingPermission")
    fun reminder(reminder: Reminder, now: Instant, zone: ZoneId): Boolean {
        if (!allowed()) return false
        manager.createNotificationChannel(NotificationChannel(CALENDAR, "Calendar reminders", NotificationManager.IMPORTANCE_HIGH))
        val tag = "${reminder.eventId}:${reminder.occurrence}"
        val intent = Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            .setAction(ACTION_OPEN_EVENT)
            .putExtra(EXTRA_EVENT_ID, reminder.eventId)
            .putExtra(EXTRA_OCCURRENCE, reminder.occurrence)
        val open = PendingIntent.getActivity(
            context, tag.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val start = reminder.start.atZone(zone)
        val today = now.atZone(zone).toLocalDate()
        val day = when (start.toLocalDate()) {
            today -> "Today"
            today.plusDays(1) -> "Tomorrow"
            else -> DateTimeFormatter.ofPattern("EEE d MMM", Locale.getDefault()).format(start)
        }
        val time = if (reminder.allDay) "$day, all day" else "$day ${DateTimeFormatter.ofPattern("HH:mm").format(start)}"
        val notification = NotificationCompat.Builder(context, CALENDAR)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(reminder.title.ifBlank { "(no title)" })
            .setContentText(listOf(time, reminder.location).filter { it.isNotBlank() }.joinToString(" · "))
            .setCategory(NotificationCompat.CATEGORY_EVENT)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setContentIntent(open)
            .setAutoCancel(true)
            .build()
        manager.notify(tag, CALENDAR.hashCode(), notification)
        return true
    }

    @SuppressLint("MissingPermission")
    fun updated(version: String) {
        if (!allowed()) return
        manager.createNotificationChannel(NotificationChannel(UPDATES, "Updates of beMAIL", NotificationManager.IMPORTANCE_LOW))
        val notification = NotificationCompat.Builder(context, UPDATES)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("beMAIL was updated")
            .setContentText("You now have version $version")
            .setContentIntent(open(null))
            .setAutoCancel(true)
            .build()
        manager.notify(UPDATES, 0, notification)
    }

    @SuppressLint("MissingPermission")
    fun notSent(subject: String, reason: String) {
        if (!allowed()) return
        manager.createNotificationChannel(NotificationChannel(PROBLEMS, "Sending problems", NotificationManager.IMPORTANCE_DEFAULT))
        val notification = NotificationCompat.Builder(context, PROBLEMS)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("Not sent: ${subject.ifBlank { "(no subject)" }}")
            .setContentText(reason)
            .setStyle(NotificationCompat.BigTextStyle().bigText(reason))
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setContentIntent(open(null))
            .setAutoCancel(true)
            .build()
        manager.notify(PROBLEMS, subject.hashCode(), notification)
    }
}
