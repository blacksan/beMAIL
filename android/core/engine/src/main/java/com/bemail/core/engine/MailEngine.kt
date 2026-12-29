package com.bemail.core.engine

import com.bemail.core.engine.ffi.MailCoreInterface
import com.bemail.core.engine.ffi.MailEvent
import com.bemail.core.engine.ffi.MailException
import com.bemail.core.engine.ffi.MailListener
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext

/** The pause after re-reading, so that a long download does not re-read on every message. */
private const val SETTLE_MS = 250L

fun MailException.toFailure(): MailFailure = when (this) {
    is MailException.Auth -> MailFailure(FailureKind.PASSWORD, text)
    is MailException.Connect -> MailFailure(FailureKind.CONNECTION, text)
    is MailException.Tls -> MailFailure(FailureKind.CERTIFICATE, text)
    is MailException.Server -> MailFailure(FailureKind.SERVER, text)
    is MailException.Unsupported -> MailFailure(FailureKind.UNSUPPORTED, text)
    is MailException.Invalid -> MailFailure(FailureKind.INPUT, text)
    is MailException.NotFound -> MailFailure(FailureKind.GONE, text)
    is MailException.Secrets -> MailFailure(FailureKind.SECRETS, text)
    is MailException.Storage -> MailFailure(FailureKind.STORAGE, text)
}

/**
 * The one engine of the process. It is opened on first use, always off the main thread, and every call to it goes
 * through [call].
 */
class MailEngine(
    private val io: CoroutineDispatcher = Dispatchers.IO,
    private val open: (MailListener) -> MailCoreInterface,
) : MailListener {
    private val lock = Any()
    private var core: MailCoreInterface? = null

    private val revisions = MutableStateFlow(0L)
    private val calendarRevisions = MutableStateFlow(0L)
    private val _events = MutableSharedFlow<MailEvent>(extraBufferCapacity = 64, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val events: SharedFlow<MailEvent> = _events.asSharedFlow()

    /** Called by the engine, on its own thread. */
    override fun onEvent(event: MailEvent) {
        revisions.update { it + 1 }
        if (event is MailEvent.CalendarChanged || event is MailEvent.AccountsChanged) calendarRevisions.update { it + 1 }
        _events.tryEmit(event)
    }

    /** At once, then whenever calendars may have changed. Never misses the last change. */
    fun calendarChanges(): Flow<Unit> = calendarRevisions.map { }

    private fun core(): MailCoreInterface = synchronized(lock) { core ?: open(this).also { core = it } }

    suspend fun <T> call(work: MailCoreInterface.() -> T): T = withContext(io) {
        try {
            core().work()
        } catch (e: MailException) {
            throw e.toFailure()
        } catch (e: CancellationException) {
            throw e
        } catch (e: MailFailure) {
            throw e
        } catch (e: Exception) {
            throw MailFailure(FailureKind.STORAGE, "The mail engine stopped unexpectedly (${e.javaClass.simpleName})")
        }
    }

    /**
     * [read] now, and again after anything changes. A read that fails emits nothing: the screen keeps what it had and
     * the next change tries again.
     */
    fun <T : Any> watch(read: MailCoreInterface.(revision: Long) -> T): Flow<T> = flow {
        revisions.collect { revision ->
            val value = try {
                call { read(revision) }
            } catch (e: MailFailure) {
                null
            }
            if (value != null) emit(value)
            delay(SETTLE_MS)
        }
    }.flowOn(io)
}
