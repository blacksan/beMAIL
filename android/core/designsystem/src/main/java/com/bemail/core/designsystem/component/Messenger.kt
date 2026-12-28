package com.bemail.core.designsystem.component

import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.receiveAsFlow

class UiMessage(
    val text: String,
    val actionLabel: String? = null,
    val millis: Long = 4_000,
    val onAction: () -> Unit = {},
)

/** Snackbar messages that must outlive the screen that raised them (undo after leaving a screen). */
class Messenger {
    private val channel = Channel<UiMessage>(Channel.BUFFERED)
    val messages = channel.receiveAsFlow()

    fun show(message: UiMessage) {
        channel.trySend(message)
    }

    fun show(text: String) = show(UiMessage(text))
}
