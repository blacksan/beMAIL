package com.bemail.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.bemail.app.update.UpdateSource

/** Points the updater at the test's own server. */
class UpdateFrom : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val base = intent.getStringExtra("base") ?: return
        (context.applicationContext as BeMailApplication).container.updater.useSource(UpdateSource("$base/releases", "$base/download/"))
    }
}
