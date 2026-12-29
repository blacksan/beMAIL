package com.bemail.app

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.bemail.core.engine.ffi.Query
import com.bemail.core.engine.ffi.Scope
import com.bemail.core.model.MailFailure
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.first

private const val SYNC = "sync"
private const val SEND = "send"
private const val UPDATE = "update"
private const val CHECK_MS = 90_000L
private const val CALENDAR_MS = 30_000L

private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

/** The background jobs: a periodic check, and one that sees a queued message out. */
object Work {
    fun periodic(context: Context, minutes: Int) {
        val work = WorkManager.getInstance(context)
        if (minutes <= 0) {
            work.cancelUniqueWork(SYNC)
            return
        }
        val request = PeriodicWorkRequestBuilder<SyncWorker>(minutes.toLong(), TimeUnit.MINUTES).setConstraints(online).build()
        work.enqueueUniquePeriodicWork(SYNC, ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    /** Installs a downloaded update once the app has been out of sight for a while. */
    fun update(context: Context) {
        val request = OneTimeWorkRequestBuilder<UpdateWorker>().setInitialDelay(10, TimeUnit.MINUTES).build()
        WorkManager.getInstance(context).enqueueUniqueWork(UPDATE, ExistingWorkPolicy.REPLACE, request)
    }

    fun cancelUpdate(context: Context) {
        WorkManager.getInstance(context).cancelUniqueWork(UPDATE)
    }

    fun send(context: Context) {
        val request = OneTimeWorkRequestBuilder<SendWorker>()
            .setInitialDelay(10, TimeUnit.SECONDS)
            .setConstraints(online)
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork(SEND, ExistingWorkPolicy.REPLACE, request)
    }
}

/**
 * One check of every account: sends what is waiting, fetches what is new and, if the app is not on screen, tells the
 * user about it.
 */
internal suspend fun checkAndNotify(context: Context, container: AppContainer) {
    val repository = container.real.mail
    val accounts = repository.observeAccounts().first()
    if (accounts.isEmpty()) return
    val arrivals = container.engine.call {
        check(CHECK_MS.toULong())
        takeArrivals()
    }
    // The calendar after the mail, and never in its way.
    try {
        container.calendar.refresh(CALENDAR_MS)
    } catch (e: MailFailure) {
        // The calendar page shows what is wrong.
    }
    container.reminders.sync()
    if (container.foreground) return
    val notifier = Notifier(context)
    notifier.channels(accounts)
    val byId = accounts.associateBy { it.id }
    repository.rows(arrivals.map { it.message.toString() }).filter { it.unread }.forEach { row ->
        byId[row.accountId]?.let { notifier.newMail(it, row) }
    }
}

private val Context.container get() = (applicationContext as BeMailApplication).container

class SyncWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result = try {
        checkAndNotify(applicationContext, applicationContext.container)
        Result.success()
    } catch (e: MailFailure) {
        Result.retry()
    }
}

/** The installation ends this process, so nothing may follow it. */
class UpdateWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val container = applicationContext.container
        if (!container.foreground) container.updater.installQuietly()
        return Result.success()
    }
}

/** Retries, with growing pauses, while anything is still in the outbox. */
class SendWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result = try {
        val container = applicationContext.container
        checkAndNotify(applicationContext, container)
        val waiting = container.engine.call { list(Query(Scope.Outbox, null, false, "", false), 0).ids.size }
        if (waiting > 0 && runAttemptCount < 8) Result.retry() else Result.success()
    } catch (e: MailFailure) {
        Result.retry()
    }
}
