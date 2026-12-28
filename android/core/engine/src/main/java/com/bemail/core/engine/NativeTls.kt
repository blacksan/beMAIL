package com.bemail.core.engine

import android.content.Context

/** Hands the engine what it needs to check certificates with the phone's own trust store. */
object NativeTls {
    private external fun init(context: Context)

    /** Must run before the engine is opened. */
    fun initialise(context: Context) {
        System.loadLibrary("bemail_mobile")
        init(context.applicationContext)
    }
}
