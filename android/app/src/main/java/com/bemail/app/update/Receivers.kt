package com.bemail.app.update

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import androidx.core.content.IntentCompat
import com.bemail.app.BeMailApplication
import com.bemail.app.Notifier

private val Context.container get() = (applicationContext as BeMailApplication).container

/** How the system answered an installation. Only the system can send this. */
class InstallResult : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val container = context.container
        when (val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_SUCCESS -> Unit
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirm = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
                if (container.foreground && confirm != null) {
                    context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                } else {
                    // Nobody is there to answer: it waits for the next time beMAIL is opened.
                    container.updater.refused(PackageInstaller.STATUS_FAILURE_ABORTED)
                }
            }
            else -> container.updater.refused(status)
        }
    }
}

/** The first thing to run in a new version: says so, as the installation closed the app. */
class Updated : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        context.container.updater.justInstalled()?.let { Notifier(context).updated(it) }
    }
}
