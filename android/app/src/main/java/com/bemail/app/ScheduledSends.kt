package com.bemail.app

import com.bemail.core.data.MailRepository
import com.bemail.core.data.SendTicket
import com.bemail.core.model.Draft

/** Makes sure a queued message also leaves if the app is closed right after. */
class ScheduledSends(private val inner: MailRepository, private val onQueued: () -> Unit) : MailRepository by inner {
    override suspend fun queueSend(draft: Draft): SendTicket = inner.queueSend(draft).also { onQueued() }
}
