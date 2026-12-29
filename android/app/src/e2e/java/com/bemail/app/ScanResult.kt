package com.bemail.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Stands in for the camera, which an emulator cannot point at a code: opens what a scanned code would open. */
class ScanResult : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val code = intent.getStringExtra("code") ?: return
        (context.applicationContext as BeMailApplication).container.requests.trySend(ImportKey(code))
    }
}
