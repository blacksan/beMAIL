package com.bemail.app.update

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.edit
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.DigestInputStream
import java.security.MessageDigest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Where releases are listed and where their files must lie. */
data class UpdateSource(
    val list: String = "https://api.github.com/repos/blacksan/beMAIL/releases?per_page=30",
    val downloads: String = "https://github.com/blacksan/beMAIL/releases/download/",
)

private const val HOUR = 60 * 60 * 1000L
private const val CONSENT = 10 * 60 * 1000L
private const val MAX_LIST = 4 * 1024 * 1024

/**
 * Keeps beMAIL up to date from its GitHub releases. The download is checked against the published fingerprint, and
 * Android itself refuses anything not signed with the key of the installed app.
 */
class Updater(
    context: Context,
    private val scope: CoroutineScope,
    private val current: String,
    private val wanted: suspend () -> Boolean,
) : Updates {
    private val app = context.applicationContext
    private val stored = app.getSharedPreferences("update", Context.MODE_PRIVATE)
    private val folder = File(app.cacheDir, "update")
    private val _state = MutableStateFlow<UpdateState>(UpdateState.None())
    override val state: StateFlow<UpdateState> = _state
    private var job: Job? = null

    /** Test builds never update by themselves, unless a test says from where. */
    private var automatic = '-' !in current && !fromStore()
    private var source = UpdateSource()

    fun useSource(other: UpdateSource) {
        source = other
        automatic = true
        stored.edit { clear() }
        opened()
    }

    private fun fromStore(): Boolean = "com.android.vending" == if (Build.VERSION.SDK_INT >= 30) {
        runCatching { app.packageManager.getInstallSourceInfo(app.packageName).installingPackageName }.getOrNull()
    } else {
        @Suppress("DEPRECATION")
        app.packageManager.getInstallerPackageName(app.packageName)
    }

    private fun run(work: suspend () -> Unit) {
        if (job?.isActive == true) return
        job = scope.launch { work() }
    }

    /** The app has come on screen. */
    fun opened() = run {
        if (!automatic) return@run
        // Back from the settings page where installing had to be allowed.
        val consented = System.currentTimeMillis() - stored.getLong("asked", 0) in 0..CONSENT && mayInstall()
        stored.edit { remove("asked") }
        val known = known()
        if (known != null && withContext(Dispatchers.IO) { downloaded(known) }) {
            _state.value = UpdateState.Ready(known.version)
            if (consented) install(known)
            return@run
        }
        if (!wanted()) return@run
        val due = System.currentTimeMillis() - stored.getLong("checked", 0) !in 0 until HOUR
        val release = if (due) look(asked = false) else known
        if (release != null) fetchOrOffer(release)
    }

    override fun advance() = run {
        val known = known()
        when (_state.value) {
            is UpdateState.Ready -> if (known != null) askOrInstall(known)
            is UpdateState.Available -> if (known != null) fetch(known, asked = true)
            else -> look(asked = true)?.let { fetch(it, asked = true) }
        }
    }

    /** With the app out of sight. True if an installation was started. */
    suspend fun installQuietly(): Boolean {
        val known = known() ?: return false
        // Before Android 12 the system always asks, and there is nobody to answer.
        if (Build.VERSION.SDK_INT < 31 || !mayInstall() || !wanted() || !withContext(Dispatchers.IO) { downloaded(known) }) return false
        return install(known)
    }

    /** How the system answered an installation; success ends this process instead. */
    fun refused(status: Int) {
        stored.edit { remove("installing") }
        val known = known()
        _state.value = if (status == PackageInstaller.STATUS_FAILURE_ABORTED && known != null) {
            UpdateState.Ready(known.version)
        } else {
            folder.deleteRecursively()
            UpdateState.Failed(
                when (status) {
                    PackageInstaller.STATUS_FAILURE_STORAGE -> "There is not enough free space"
                    PackageInstaller.STATUS_FAILURE_BLOCKED -> "This phone does not allow it"
                    PackageInstaller.STATUS_FAILURE_CONFLICT -> "The new version is signed with a different key"
                    else -> "Android did not install it"
                },
            )
        }
    }

    /** This version, if it was put here by [install]; answers once. */
    fun justInstalled(): String? = stored.getString("installing", null)?.takeIf { it == current }.also {
        stored.edit { clear() }
        folder.deleteRecursively()
    }

    private fun mayInstall() = app.packageManager.canRequestPackageInstalls()

    private fun file(release: Release) = File(folder, "beMAIL-${release.version}.apk")

    /** The newest release seen, while it is newer than this one. */
    private fun known(): Release? {
        val version = stored.getString("version", null) ?: return null
        if (!Releases.isNewer(version, current)) return null
        return Release(version, stored.getString("url", "")!!, stored.getLong("size", 0), stored.getString("sha256", "")!!)
    }

    private fun fail(asked: Boolean, reason: String) {
        _state.value = if (asked) UpdateState.Failed(reason) else UpdateState.None()
    }

    private suspend fun look(asked: Boolean): Release? {
        _state.value = UpdateState.Checking
        val found = try {
            withContext(Dispatchers.IO) {
                val json = open(source.list) { it.inputStream.use { s -> s.readNBytesUpTo(MAX_LIST).decodeToString() } }
                Releases.newest(json, source.downloads)
            }
        } catch (e: IOException) {
            fail(asked, "GitHub could not be reached")
            return null
        }
        stored.edit { putLong("checked", System.currentTimeMillis()) }
        if (found == null || !Releases.isNewer(found.version, current)) {
            _state.value = UpdateState.None(checked = asked)
            return null
        }
        stored.edit {
            putString("version", found.version)
            putString("url", found.url)
            putLong("size", found.size)
            putString("sha256", found.sha256)
        }
        return found
    }

    private suspend fun fetchOrOffer(release: Release) {
        val costs = app.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered
        if (costs) _state.value = UpdateState.Available(release.version, release.size) else fetch(release, asked = false)
    }

    private suspend fun fetch(release: Release, asked: Boolean) {
        _state.value = UpdateState.Downloading(release.version, 0, asked)
        try {
            withContext(Dispatchers.IO) {
                if (!downloaded(release)) download(release) { _state.value = UpdateState.Downloading(release.version, it, asked) }
            }
            _state.value = UpdateState.Ready(release.version)
        } catch (e: IOException) {
            if (asked) _state.value = UpdateState.Failed(e.message ?: "The download was interrupted") else _state.value = UpdateState.None()
        }
    }

    private fun <T> open(url: String, read: (HttpURLConnection) -> T): T {
        val connection = URL(url).openConnection() as? HttpURLConnection ?: throw IOException("not a web address")
        try {
            connection.connectTimeout = 15_000
            connection.readTimeout = 20_000
            // GitHub asks for a name; it gets no version and nothing about the phone.
            connection.setRequestProperty("User-Agent", "beMAIL")
            if (connection.responseCode != 200) throw IOException("The server answered ${connection.responseCode}")
            return read(connection)
        } finally {
            connection.disconnect()
        }
    }

    private fun download(release: Release, progress: (Int) -> Unit) {
        folder.deleteRecursively()
        folder.mkdirs()
        val part = File(folder, "part")
        open(release.url) { connection ->
            var done = 0L
            var shown = 0
            val chunk = ByteArray(64 * 1024)
            connection.inputStream.use { from ->
                part.outputStream().use { to ->
                    while (true) {
                        val n = from.read(chunk)
                        if (n < 0) break
                        done += n
                        if (done > release.size) throw IOException("The download is not the published file")
                        to.write(chunk, 0, n)
                        val percent = (done * 100 / release.size).toInt()
                        if (percent > shown) {
                            shown = percent
                            progress(percent)
                        }
                    }
                }
            }
        }
        if (fingerprint(part) != release.sha256) {
            part.delete()
            throw IOException("The download is not the published file")
        }
        if (!part.renameTo(file(release))) throw IOException("The download could not be saved")
    }

    private fun downloaded(release: Release): Boolean {
        val file = file(release)
        return file.length() == release.size && fingerprint(file) == release.sha256
    }

    private suspend fun askOrInstall(release: Release) {
        if (mayInstall()) {
            install(release)
            return
        }
        stored.edit { putLong("asked", System.currentTimeMillis()) }
        app.startActivity(
            Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.fromParts("package", app.packageName, null))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    private suspend fun install(release: Release): Boolean {
        _state.value = UpdateState.Installing(release.version)
        stored.edit(commit = true) { putString("installing", release.version) }
        return try {
            withContext(Dispatchers.IO) { hand(file(release)) }
            true
        } catch (e: IOException) {
            stored.edit { remove("installing") }
            _state.value = UpdateState.Failed("Android could not take the file")
            false
        }
    }

    /** Gives the file to the system, which checks its signature and tells [InstallResult] how it went. */
    private fun hand(file: File) {
        val installer = app.packageManager.packageInstaller
        installer.mySessions.forEach { old -> runCatching { installer.abandonSession(old.sessionId) } }
        val wish = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(app.packageName)
            setSize(file.length())
            if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(wish)
        installer.openSession(id).use { session ->
            session.openWrite("beMAIL", 0, file.length()).use { to ->
                file.inputStream().use { it.copyTo(to) }
                session.fsync(to)
            }
            val answer = PendingIntent.getBroadcast(
                app, id, Intent(app, InstallResult::class.java),
                // The system fills in the outcome.
                PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0,
            )
            session.commit(answer.intentSender)
        }
    }
}

internal fun fingerprint(file: File): String {
    val digest = MessageDigest.getInstance("SHA-256")
    DigestInputStream(file.inputStream(), digest).use { input ->
        val chunk = ByteArray(64 * 1024)
        while (input.read(chunk) >= 0) Unit
    }
    return digest.digest().joinToString("") { "%02x".format(it) }
}

/** Everything up to [limit] bytes; more than that is an error. */
private fun java.io.InputStream.readNBytesUpTo(limit: Int): ByteArray {
    val out = java.io.ByteArrayOutputStream()
    val chunk = ByteArray(16 * 1024)
    while (true) {
        val n = read(chunk)
        if (n < 0) return out.toByteArray()
        out.write(chunk, 0, n)
        if (out.size() > limit) throw IOException("The list of releases is too long")
    }
}
