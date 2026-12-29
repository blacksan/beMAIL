package com.bemail.app

import android.content.Context
import androidx.navigation3.runtime.NavKey
import com.bemail.app.update.Updater
import com.bemail.core.data.CalendarRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.datastore.DataStoreDraftRepository
import com.bemail.core.datastore.DataStoreSettingsRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.engine.EngineAccountManager
import com.bemail.core.engine.EngineCalendarRepository
import com.bemail.core.engine.EngineDraftRepository
import com.bemail.core.engine.EngineMailRepository
import com.bemail.core.engine.FileStaging
import com.bemail.core.engine.KeystoreSecrets
import com.bemail.core.engine.MailEngine
import com.bemail.core.engine.NativeTls
import com.bemail.core.engine.ffi.MailCore
import com.bemail.core.engine.ffi.HtmlTheme
import com.bemail.core.engine.ffi.renderHtml
import com.bemail.feature.message.HtmlRenderer
import com.bemail.feature.message.RenderedMail
import java.io.File
import java.time.Clock
import java.time.ZoneId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first

/** Manual dependency injection: a handful of singletons. */
class AppContainer(context: Context) {
    private val app = context.applicationContext

    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val clock: Clock = Clock.systemDefaultZone()
    val messenger = Messenger()
    val settings = DataStoreSettingsRepository(app)
    val staging = FileStaging(app)

    /** Screens asked for from outside: a tapped notification or a message being shared to us. */
    val requests = Channel<NavKey>(Channel.BUFFERED)

    /** Whether a screen of the app is showing; set by the application's lifecycle. */
    @Volatile
    var foreground = false

    /** Where the engine keeps mail: private to the app and left out of backups. */
    private val mailDir = File(app.noBackupFilesDir, "mail")

    val engine = MailEngine { listener ->
        NativeTls.initialise(app)
        MailCore.open(mailDir.path, KeystoreSecrets(File(app.noBackupFilesDir, "secrets")), listener, foreground)
    }

    /** The phone's time zone; moved on by the application when it changes. */
    val zone = MutableStateFlow(ZoneId.systemDefault())

    val calendar: CalendarRepository = EngineCalendarRepository(engine)

    val reminders by lazy { Reminders(app, calendar, clock) { ZoneId.systemDefault() } }

    val engineDrafts by lazy { EngineDraftRepository(engine, DataStoreDraftRepository(app)) }

    val updater by lazy { Updater(app, scope, BuildConfig.VERSION_NAME) { settings.settings.first().autoUpdate } }

    val real: AppEnv by lazy {
        val repository: MailRepository = ScheduledSends(EngineMailRepository(engine, engineDrafts)) { Work.send(app) }
        AppEnv(
            mail = repository,
            drafts = engineDrafts,
            settings = settings,
            clock = clock,
            messenger = messenger,
            scope = scope,
            staging = staging,
            accounts = EngineAccountManager(engine, engineDrafts, mailDir) { settings.settings.first().checkMinutes },
            attachments = Attachments(app, repository),
            renderer = HtmlRenderer { html, remote, colours ->
                val theme = colours?.let {
                    HtmlTheme(it.dark, it.background.toUInt(), it.text.toUInt(), it.muted.toUInt(), it.link.toUInt())
                }
                val rendered = renderHtml(html, remote, theme)
                RenderedMail(rendered.document, rendered.blockedRemote)
            },
            updates = updater,
            calendar = calendar,
            zone = zone,
        )
    }
}
