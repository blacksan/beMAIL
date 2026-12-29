package com.bemail.app

import com.bemail.core.data.AccountManager
import com.bemail.core.data.AttachmentStaging
import com.bemail.core.data.CalendarRepository
import com.bemail.core.data.DraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.data.SettingsRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.feature.message.AttachmentHandler
import com.bemail.feature.message.HtmlRenderer
import com.bemail.app.update.Updates
import java.time.Clock
import java.time.ZoneId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.StateFlow

/** What the screens are built from: real mail over the engine. */
class AppEnv(
    val mail: MailRepository,
    val drafts: DraftRepository,
    val settings: SettingsRepository,
    val clock: Clock,
    val messenger: Messenger,
    val scope: CoroutineScope,
    val staging: AttachmentStaging,
    val accounts: AccountManager,
    val attachments: AttachmentHandler?,
    val renderer: HtmlRenderer?,
    val updates: Updates,
    val calendar: CalendarRepository,
    /** The phone's time zone, again when it changes. */
    val zone: StateFlow<ZoneId>,
)
