package com.bemail.feature.accounts

import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.Security
import com.bemail.core.model.ServerSetup
import com.bemail.core.model.Validation
import java.nio.ByteBuffer
import java.nio.CharBuffer

/** The "Other account" form. The password is not part of it: it is never kept in state that could be saved. */
data class AccountForm(
    val protocol: AccountKind = AccountKind.IMAP,
    val email: String = "",
    val incomingHost: String = "",
    val incomingPort: String = "993",
    val outgoingHost: String = "",
    val outgoingPort: String = "465",
    val incomingSecurity: Security = Security.TLS,
    val outgoingSecurity: Security = Security.TLS,
    /** Blank means the email address. */
    val username: String = "",
    val name: String = "",
    val displayName: String = "",
    val leaveOnServer: Boolean = true,
    /** Blank keeps mail on the server for good. */
    val deleteAfterDays: String = "",
    val inAllInboxes: Boolean = true,
    /** Whether the server fields still hold our suggestion, so a new address may replace it. */
    val suggested: Boolean = true,
    val submitted: Boolean = false,
) {
    val emailError get() = submitted && !Validation.isEmail(email)
    val incomingHostError get() = submitted && !Validation.isHost(incomingHost)
    val incomingPortError get() = submitted && !Validation.isPort(incomingPort)
    val outgoingHostError get() = submitted && !Validation.isHost(outgoingHost)
    val outgoingPortError get() = submitted && !Validation.isPort(outgoingPort)
    val daysError get() = submitted && !daysValid

    private val asksDays get() = protocol == AccountKind.POP3 && leaveOnServer
    private val daysValid get() = !asksDays || deleteAfterDays.isBlank() || deleteAfterDays.trim().toIntOrNull()?.let { it in 1..3650 } == true

    val isValid: Boolean
        get() = Validation.isEmail(email) && Validation.isHost(incomingHost) && Validation.isPort(incomingPort) &&
            Validation.isHost(outgoingHost) && Validation.isPort(outgoingPort) && daysValid

    /** The domain the server suggestion was made for, if one is showing. */
    val suggestionDomain: String? get() = Validation.domainOf(email).takeIf { suggested }

    val isGmail: Boolean get() = incomingHost.trim().equals(GMAIL_IMAP, ignoreCase = true)

    /** Microsoft's own mail, which takes no passwords from mail apps. */
    val isOutlookAddress: Boolean get() = Validation.domainOf(email) in OUTLOOK_DOMAINS

    private val prefix get() = if (protocol == AccountKind.POP3) "pop" else "imap"

    private fun suggest(): AccountForm {
        if (!suggested) return this
        val domain = Validation.domainOf(email)
        return copy(
            incomingHost = domain?.let { "$prefix.$it" }.orEmpty(),
            outgoingHost = domain?.let { "smtp.$it" }.orEmpty(),
        )
    }

    fun withEmail(value: String) = copy(email = value).suggest()

    fun withProtocol(value: AccountKind): AccountForm {
        val standard = incomingPort in INCOMING_PORTS
        return copy(protocol = value, incomingPort = if (standard) incomingPort(value, incomingSecurity) else incomingPort).suggest()
    }

    fun withIncomingSecurity(value: Security) = copy(
        incomingSecurity = value,
        incomingPort = if (incomingPort in INCOMING_PORTS) incomingPort(protocol, value) else incomingPort,
    )

    fun withOutgoingSecurity(value: Security) = copy(
        outgoingSecurity = value,
        outgoingPort = if (outgoingPort == "465" || outgoingPort == "587") {
            if (value == Security.TLS) "465" else "587"
        } else {
            outgoingPort
        },
    )

    /** The two usual ports each belong to one kind of encryption; any other port keeps the choice. */
    fun withOutgoingPort(value: String) = copy(
        outgoingPort = value,
        outgoingSecurity = when (value.trim()) {
            "587" -> Security.STARTTLS
            "465" -> Security.TLS
            else -> outgoingSecurity
        },
    )

    fun withServers(
        incomingHost: String = this.incomingHost,
        outgoingHost: String = this.outgoingHost,
    ) = copy(incomingHost = incomingHost, outgoingHost = outgoingHost, suggested = false)

    /** Fills in what discovery found, unless the user has typed server names. */
    fun discovered(found: AccountSetup): AccountForm = if (!suggested) {
        this
    } else {
        copy(
            incomingHost = found.incoming.host,
            incomingPort = found.incoming.port.toString(),
            incomingSecurity = found.incoming.security,
            outgoingHost = found.outgoing.host,
            outgoingPort = found.outgoing.port.toString(),
            outgoingSecurity = found.outgoing.security,
            protocol = found.kind.takeIf { it == AccountKind.IMAP || it == AccountKind.POP3 } ?: protocol,
            username = found.username.takeIf { it != found.email }.orEmpty(),
        )
    }

    fun toSetup() = AccountSetup(
        email = email.trim(),
        kind = protocol,
        incoming = ServerSetup(incomingHost.trim(), incomingPort.trim().toInt(), incomingSecurity),
        outgoing = ServerSetup(outgoingHost.trim(), outgoingPort.trim().toInt(), outgoingSecurity),
        name = name.trim().ifEmpty { email.trim().substringAfter('@') },
        displayName = displayName.trim(),
        username = username.trim().ifEmpty { email.trim() },
        leaveOnServer = leaveOnServer,
        deleteAfterDays = deleteAfterDays.trim().toIntOrNull().takeIf { asksDays },
        inAllInboxes = inAllInboxes,
    )

    companion object {
        const val GMAIL_IMAP = "imap.gmail.com"
        private val OUTLOOK_DOMAINS = setOf("outlook.com", "hotmail.com", "live.com", "msn.com")
        private val INCOMING_PORTS = setOf("993", "995", "143", "110")

        private fun incomingPort(protocol: AccountKind, security: Security) = when {
            protocol == AccountKind.POP3 -> if (security == Security.TLS) "995" else "110"
            else -> if (security == Security.TLS) "993" else "143"
        }

        /** Gmail's servers, for an account with an app password. */
        fun gmail() = AccountForm(incomingHost = GMAIL_IMAP, outgoingHost = "smtp.gmail.com", suggested = false)

        fun of(setup: AccountSetup) = AccountForm(
            protocol = setup.kind,
            email = setup.email,
            incomingHost = setup.incoming.host,
            incomingPort = setup.incoming.port.toString(),
            incomingSecurity = setup.incoming.security,
            outgoingHost = setup.outgoing.host,
            outgoingPort = setup.outgoing.port.toString(),
            outgoingSecurity = setup.outgoing.security,
            username = setup.username.takeIf { it != setup.email }.orEmpty(),
            name = setup.name,
            displayName = setup.displayName,
            leaveOnServer = setup.leaveOnServer,
            deleteAfterDays = setup.deleteAfterDays?.toString().orEmpty(),
            inAllInboxes = setup.inAllInboxes,
            suggested = false,
        )
    }
}

private val APP_PASSWORD = Regex("[a-z]{4} [a-z]{4} [a-z]{4} [a-z]{4}")

/**
 * The typed password as UTF-8, without ever making a String of it. Google shows its app passwords in groups; for
 * Gmail the spaces between them are dropped. The caller wipes the result.
 */
fun passwordBytes(typed: CharSequence, gmail: Boolean): ByteArray {
    val grouped = gmail && APP_PASSWORD.matches(typed)
    val chars = CharArray(typed.length)
    var length = 0
    for (c in typed) if (!grouped || c != ' ') chars[length++] = c
    val encoded: ByteBuffer = Charsets.UTF_8.encode(CharBuffer.wrap(chars, 0, length))
    val bytes = ByteArray(encoded.remaining())
    encoded.get(bytes)
    chars.fill('\u0000')
    if (encoded.hasArray()) encoded.array().fill(0)
    return bytes
}
