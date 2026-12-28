package com.bemail.app

import com.bemail.core.data.AccountManager
import com.bemail.core.data.AttachmentStaging
import com.bemail.core.data.DraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.data.SettingsRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.feature.message.AttachmentHandler
import com.bemail.feature.message.HtmlRenderer
import java.time.Clock
import kotlinx.coroutines.CoroutineScope

/** What the screens are built from: real mail over the engine, or demo mail. */
class AppEnv(
    val mail: MailRepository,
    val drafts: DraftRepository,
    val settings: SettingsRepository,
    val clock: Clock,
    val messenger: Messenger,
    val scope: CoroutineScope,
    val staging: AttachmentStaging,
    /** Null in demo mail, which has no real accounts. */
    val accounts: AccountManager? = null,
    val attachments: AttachmentHandler? = null,
    val renderer: HtmlRenderer? = null,
)
