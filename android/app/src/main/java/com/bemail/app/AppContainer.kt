package com.bemail.app

import android.app.Application
import android.content.Context
import com.bemail.core.data.DemoMailRepository
import com.bemail.core.data.DraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.data.SettingsRepository
import com.bemail.core.datastore.DataStoreDraftRepository
import com.bemail.core.datastore.DataStoreSettingsRepository
import com.bemail.core.designsystem.component.Messenger
import java.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob

/**
 * Manual dependency injection: a handful of singletons. Stage 2 replaces [DemoMailRepository] here with the
 * implementation over the Rust engine.
 */
class AppContainer(
    val mail: MailRepository,
    val drafts: DraftRepository,
    val settings: SettingsRepository,
    val clock: Clock,
    val messenger: Messenger,
    val scope: CoroutineScope,
) {
    companion object {
        fun create(context: Context): AppContainer {
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
            val clock = Clock.systemDefaultZone()
            val drafts = DataStoreDraftRepository(context)
            return AppContainer(
                mail = DemoMailRepository(clock, scope, drafts),
                drafts = drafts,
                settings = DataStoreSettingsRepository(context),
                clock = clock,
                messenger = Messenger(),
                scope = scope,
            )
        }
    }
}

class BeMailApplication : Application() {
    val container by lazy { AppContainer.create(this) }
}
