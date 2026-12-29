package com.bemail.app.update

import kotlinx.coroutines.flow.StateFlow

sealed interface UpdateState {
    /** Nothing newer is known. [checked] is whether that has just been asked. */
    data class None(val checked: Boolean = false) : UpdateState
    data object Checking : UpdateState

    /** Not downloaded by itself, as the connection may cost money. */
    data class Available(val version: String, val size: Long) : UpdateState

    /** [asked] is false when it started by itself, which the inbox does not mention. */
    data class Downloading(val version: String, val percent: Int, val asked: Boolean) : UpdateState
    data class Ready(val version: String) : UpdateState
    data class Installing(val version: String) : UpdateState

    /** Only for something the user asked for. */
    data class Failed(val reason: String) : UpdateState
}

/** What the screens see of updating. */
interface Updates {
    val state: StateFlow<UpdateState>

    /** The next step, whatever that is now: ask, download or install. */
    fun advance()
}
