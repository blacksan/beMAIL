package com.bemail.core.ui

import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale

/** "17:42" today, "Sun" within the week, then "3 Mar" (with the year when it differs). Always 24 hour. */
fun listTime(at: Instant, now: Instant, zone: ZoneId, locale: Locale = Locale.getDefault()): String {
    val then = at.atZone(zone)
    val today = now.atZone(zone).toLocalDate()
    val days = ChronoUnit.DAYS.between(then.toLocalDate(), today)
    val pattern = when {
        days <= 0L -> "HH:mm"
        days < 7L -> "EEE"
        then.year == today.year -> "d MMM"
        else -> "d MMM yyyy"
    }
    return DateTimeFormatter.ofPattern(pattern, locale).format(then)
}

fun isToday(at: Instant, now: Instant, zone: ZoneId): Boolean =
    !at.atZone(zone).toLocalDate().isBefore(now.atZone(zone).toLocalDate())

fun fileSize(bytes: Long): String = when {
    bytes >= 1_000_000 -> String.format(Locale.US, "%.1f MB", bytes / 1_000_000.0)
    bytes >= 1_000 -> "${bytes / 1_000} KB"
    else -> "$bytes B"
}

/** A date in full, for quoted mail: "9 Mar 2026 17:42". */
fun fullTime(at: Instant, zone: ZoneId, locale: Locale = Locale.getDefault()): String =
    DateTimeFormatter.ofPattern("d MMM yyyy HH:mm", locale).format(at.atZone(zone))
