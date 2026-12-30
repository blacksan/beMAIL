package com.bemail.app

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.Network
import androidx.core.content.ContextCompat
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import com.bemail.app.update.UpdateState
import com.bemail.core.engine.ffi.MailEvent
import com.bemail.core.model.MailFailure
import java.time.ZoneId
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** Connects the engine to Android: foreground, network, background work and notifications. */
class BeMailApplication : Application() {
    val container by lazy { AppContainer(this) }

    override fun onCreate() {
        super.onCreate()
        val container = container
        val scope = container.scope

        ProcessLifecycleOwner.get().lifecycle.addObserver(
            object : DefaultLifecycleObserver {
                override fun onStart(owner: LifecycleOwner) = foreground(true)
                override fun onStop(owner: LifecycleOwner) = foreground(false)
            },
        )

        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    // Sends what was queued and replays changes made offline, without waiting for the next try.
                    if (container.foreground) withEngine { container.engine.call { sync(null) } }
                }
            },
        )

        scope.launch {
            container.settings.settings.map { it.checkMinutes }.distinctUntilChanged()
                .collect { Work.periodic(this@BeMailApplication, it) }
        }

        scope.launch {
            container.engine.events.collect { event ->
                when (event) {
                    is MailEvent.Sent -> if (container.foreground) container.messenger.show("Sent: ${event.subject.ifBlank { "(no subject)" }}")
                    is MailEvent.SendFailed ->
                        if (container.foreground) {
                            container.messenger.show("Not sent. ${event.text} It is in your drafts.")
                        } else {
                            Notifier(this@BeMailApplication).notSent(event.subject, event.text)
                        }
                    // Mail that arrives while the app is on screen needs no notification later.
                    is MailEvent.MailChanged -> if (container.foreground) withEngine { container.engine.call { takeArrivals() } }
                    is MailEvent.AccountsChanged -> withEngine {
                        Notifier(this@BeMailApplication).channels(container.real.mail.observeAccounts().first())
                    }
                    // What was added, moved or removed may ring at another time now.
                    is MailEvent.CalendarChanged -> {
                        scope.launch { container.reminders.sync() }
                        scope.launch { container.agenda.sync() }
                    }
                    else -> Unit
                }
            }
        }

        // Also the first time, which brings a widget that is out of date up to date.
        scope.launch {
            container.settings.settings.map { it.themeMode to it.wallpaperColors }.distinctUntilChanged()
                .collect { container.agenda.sync() }
        }

        ContextCompat.registerReceiver(
            this,
            object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    container.zone.value = ZoneId.systemDefault()
                }
            },
            IntentFilter(Intent.ACTION_TIMEZONE_CHANGED),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        scope.launch { container.reminders.sync() }

        // Tidy up what earlier runs left behind.
        scope.launch(kotlinx.coroutines.Dispatchers.IO) { openedAttachments(this@BeMailApplication).deleteRecursively() }
        withEngine {
            container.engineDrafts.prune()
            val kept = container.engineDrafts.observeDrafts().first()
            container.staging.clean(kept.flatMap { it.attachments }.map { it.uri }.toSet())
        }
    }

    private fun foreground(on: Boolean) {
        container.foreground = on
        if (on) {
            container.zone.value = ZoneId.systemDefault()
            Work.cancelUpdate(this)
            container.updater.opened()
        } else if (container.updater.state.value is UpdateState.Ready) {
            Work.update(this)
        }
        withEngine {
            container.engine.call {
                setWatching(on)
                if (on) sync(null)
            }
        }
    }

    /** Failures here are shown by the screens themselves, from the accounts' state. */
    private fun withEngine(work: suspend () -> Unit) {
        container.scope.launch {
            try {
                work()
            } catch (e: MailFailure) {
                // Nothing to add.
            }
        }
    }
}
