package com.bemail.core.model

import java.io.ByteArrayOutputStream
import java.util.Base64
import java.util.zip.DataFormatException
import java.util.zip.Deflater
import java.util.zip.Inflater
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** What one device hands to another: accounts without their passwords, and the app's own settings. */
data class Transfer(val accounts: List<AccountSetup>, val settings: Settings? = null)

/**
 * The text inside the QR code: `BEMAIL1:` and base64url of deflated JSON. There is no place in it for a password, on
 * purpose: a code on a screen can be photographed.
 *
 * What is read comes from outside, so everything in it is checked before it is used.
 */
object TransferCode {
    private const val MARK = "BEMAIL"
    private const val VERSION = 1

    /** The longest text that a phone's camera still reads easily from another phone's screen. */
    const val MAX_LENGTH = 900
    private const val MAX_JSON = 64 * 1024
    private const val MAX_ACCOUNTS = 50

    sealed interface Result {
        data class Read(val transfer: Transfer) : Result

        /** Some other code, such as a web address. */
        data object NotOurs : Result

        /** Made by a later beMAIL, in a form this one does not know. */
        data object Newer : Result
        data object Damaged : Result
    }

    @Serializable
    private data class WireServer(
        @SerialName("h") val host: String,
        @SerialName("p") val port: Int,
        /** STARTTLS; otherwise TLS from the start. There is no value for no encryption. */
        @SerialName("s") val startTls: Boolean = false,
    )

    @Serializable
    private data class WireAccount(
        @SerialName("e") val email: String,
        @SerialName("i") val incoming: WireServer,
        @SerialName("o") val outgoing: WireServer,
        @SerialName("k") val pop3: Boolean = false,
        @SerialName("n") val name: String = "",
        @SerialName("d") val displayName: String = "",
        @SerialName("u") val username: String? = null,
        @SerialName("l") val leaveOnServer: Boolean = true,
        @SerialName("a") val deleteAfterDays: Int? = null,
        @SerialName("b") val inAllInboxes: Boolean = true,
    )

    @Serializable
    private data class WireSettings(
        @SerialName("t") val theme: String = "",
        @SerialName("w") val wallpaper: Boolean = false,
        @SerialName("m") val minutes: Int = 15,
    )

    @Serializable
    private data class Wire(
        @SerialName("a") val accounts: List<WireAccount> = emptyList(),
        @SerialName("s") val settings: WireSettings? = null,
    )

    private val json = Json { ignoreUnknownKeys = true }

    fun encode(transfer: Transfer): String {
        fun wire(server: ServerSetup) = WireServer(server.host, server.port, server.security == Security.STARTTLS)
        val wire = Wire(
            transfer.accounts.map {
                WireAccount(
                    email = it.email,
                    incoming = wire(it.incoming),
                    outgoing = wire(it.outgoing),
                    pop3 = it.kind == AccountKind.POP3,
                    name = it.name,
                    displayName = it.displayName,
                    username = it.username.takeIf { name -> name != it.email },
                    leaveOnServer = it.leaveOnServer,
                    deleteAfterDays = it.deleteAfterDays,
                    inAllInboxes = it.inAllInboxes,
                )
            },
            transfer.settings?.let { WireSettings(it.themeMode.name, it.wallpaperColors, it.checkMinutes) },
        )
        val packed = deflate(json.encodeToString(Wire.serializer(), wire).toByteArray())
        return "$MARK$VERSION:" + Base64.getUrlEncoder().withoutPadding().encodeToString(packed)
    }

    fun decode(text: String): Result {
        val match = Regex("$MARK([0-9]{1,4}):(.*)", RegexOption.DOT_MATCHES_ALL).matchEntire(text.trim()) ?: return Result.NotOurs
        if (match.groupValues[1].toInt() > VERSION) return Result.Newer
        return try {
            val wire = json.decodeFromString(Wire.serializer(), inflate(Base64.getUrlDecoder().decode(match.groupValues[2])).decodeToString())
            require(wire.accounts.size in 1..MAX_ACCOUNTS)
            Result.Read(Transfer(wire.accounts.map(::account), wire.settings?.let(::settings)))
        } catch (e: IllegalArgumentException) {
            // Also what base64 and JSON that cannot be read throw.
            Result.Damaged
        } catch (e: DataFormatException) {
            Result.Damaged
        }
    }

    private fun server(wire: WireServer): ServerSetup {
        require(Validation.isHost(wire.host) && wire.port in 1..65535)
        return ServerSetup(wire.host.trim(), wire.port, if (wire.startTls) Security.STARTTLS else Security.TLS)
    }

    private fun line(text: String) = text.filterNot { it.isISOControl() }.trim().take(200)

    private fun account(wire: WireAccount): AccountSetup {
        require(Validation.isEmail(wire.email))
        val email = wire.email.trim()
        return AccountSetup(
            email = email,
            kind = if (wire.pop3) AccountKind.POP3 else AccountKind.IMAP,
            incoming = server(wire.incoming),
            outgoing = server(wire.outgoing),
            name = line(wire.name),
            displayName = line(wire.displayName),
            username = line(wire.username.orEmpty()).ifEmpty { email },
            leaveOnServer = wire.leaveOnServer,
            deleteAfterDays = wire.deleteAfterDays?.also { require(it in 1..3650) },
            inAllInboxes = wire.inAllInboxes,
        )
    }

    private fun settings(wire: WireSettings) = Settings(
        themeMode = ThemeMode.entries.firstOrNull { it.name == wire.theme } ?: ThemeMode.SYSTEM,
        wallpaperColors = wire.wallpaper,
        checkMinutes = wire.minutes.takeIf { it == 0 || it in 15..1440 } ?: 15,
    )

    private fun deflate(data: ByteArray): ByteArray {
        val deflater = Deflater(Deflater.BEST_COMPRESSION, true)
        try {
            deflater.setInput(data)
            deflater.finish()
            val out = ByteArrayOutputStream()
            val chunk = ByteArray(1024)
            while (!deflater.finished()) out.write(chunk, 0, deflater.deflate(chunk))
            return out.toByteArray()
        } finally {
            deflater.end()
        }
    }

    /** Stops at [MAX_JSON]: a small code can unpack to gigabytes. */
    private fun inflate(data: ByteArray): ByteArray {
        val inflater = Inflater(true)
        try {
            inflater.setInput(data)
            val out = ByteArrayOutputStream()
            val chunk = ByteArray(1024)
            while (!inflater.finished()) {
                val n = inflater.inflate(chunk)
                require(n > 0 || inflater.finished())
                out.write(chunk, 0, n)
                require(out.size() <= MAX_JSON)
            }
            return out.toByteArray()
        } finally {
            inflater.end()
        }
    }
}
