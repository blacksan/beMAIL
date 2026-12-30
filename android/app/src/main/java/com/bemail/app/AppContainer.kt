package com.bemail.app

import android.annotation.SuppressLint
import android.content.Context
import android.util.Base64
import androidx.navigation3.runtime.NavKey
import com.bemail.app.update.Updater
import com.bemail.app.widget.AgendaUpdates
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
import com.bemail.core.designsystem.R as DesignR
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

    val agenda by lazy { AgendaUpdates(app, calendar, settings, clock) }

    val engineDrafts by lazy { EngineDraftRepository(engine, DataStoreDraftRepository(app)) }

    val updater by lazy { Updater(app, scope, BuildConfig.VERSION_NAME) { settings.settings.first().autoUpdate } }

    /** The app's font as a style rule, for mails in the app's colours. */
    private val fontFace by lazy {
        val data = Base64.encodeToString(fontFile(), Base64.NO_WRAP)
        "@font-face{font-family:Outfit;font-weight:100 900;src:url(data:font/ttf;base64,$data)}"
    }

    // A font is a file like any raw resource; lint only knows the usual kind.
    @SuppressLint("ResourceType")
    private fun fontFile(): ByteArray = app.resources.openRawResource(DesignR.font.outfit_variable).use { it.readBytes() }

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
                // The mail's page loads nothing, so the app's font comes with it.
                val document = if (theme == null) rendered.document else rendered.document.replaceFirst("<style>", "<style>$fontFace")
                RenderedMail(document, rendered.blockedRemote)
            },
            updates = updater,
            calendar = calendar,
            zone = zone,
        )
    }
}
