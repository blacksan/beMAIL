package com.bemail.app

import android.content.Context
import androidx.navigation3.runtime.NavKey
import com.bemail.core.data.DemoMailRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.datastore.DataStoreDraftRepository
import com.bemail.core.datastore.DataStoreSettingsRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.engine.EngineAccountManager
import com.bemail.core.engine.EngineDraftRepository
import com.bemail.core.engine.EngineMailRepository
import com.bemail.core.engine.FileStaging
import com.bemail.core.engine.KeystoreSecrets
import com.bemail.core.engine.MailEngine
import com.bemail.core.engine.NativeTls
import com.bemail.core.engine.ffi.MailCore
import com.bemail.core.engine.ffi.renderHtml
import com.bemail.feature.message.HtmlRenderer
import com.bemail.feature.message.RenderedMail
import java.io.File
import java.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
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

    val engineDrafts by lazy { EngineDraftRepository(engine, DataStoreDraftRepository(app, engine = true)) }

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
            renderer = HtmlRenderer { html, remote ->
                val rendered = renderHtml(html, remote)
                RenderedMail(rendered.document, rendered.blockedRemote)
            },
        )
    }

    val demo: AppEnv by lazy {
        val drafts = DataStoreDraftRepository(app)
        AppEnv(DemoMailRepository(clock, scope, drafts), drafts, settings, clock, messenger, scope, staging)
    }
}
