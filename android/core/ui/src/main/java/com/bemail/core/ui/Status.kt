package com.bemail.core.ui

import com.bemail.core.model.Account
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountStatus
import java.time.Clock

/** One line saying how an account is doing. */
fun statusText(account: Account, clock: Clock): String {
    fun at(time: java.time.Instant) = listTime(time, clock.instant(), clock.zone)
    return when (val status = account.status) {
        AccountStatus.New -> "Not checked yet"
        is AccountStatus.Syncing -> "Downloading ${status.done} of ${status.total}"
        is AccountStatus.UpToDate -> {
            val unread = if (account.unread > 0) " · ${account.unread} unread" else ""
            val kind = if (account.kind == AccountKind.POP3) "Checked ${at(status.at)}" else "Up to date"
            kind + unread
        }
        is AccountStatus.Offline -> "Offline since ${at(status.since)}"
        is AccountStatus.Failed -> status.text
    }
}
