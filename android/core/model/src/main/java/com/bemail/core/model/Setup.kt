package com.bemail.core.model

enum class Security(val label: String) { TLS("SSL/TLS"), STARTTLS("STARTTLS") }

data class ServerSetup(val host: String, val port: Int, val security: Security)

/** Everything about an account except its password. */
data class AccountSetup(
    val email: String,
    val kind: AccountKind,
    val incoming: ServerSetup,
    val outgoing: ServerSetup,
    val name: String = "",
    val displayName: String = "",
    val username: String = email,
    /** POP3 only. */
    val leaveOnServer: Boolean = true,
    /** POP3 with [leaveOnServer] only; null keeps mail on the server for good. */
    val deleteAfterDays: Int? = null,
    val inAllInboxes: Boolean = true,
)

enum class AddStage { INCOMING, OUTGOING, SAVING }

enum class FailureKind { PASSWORD, CONNECTION, CERTIFICATE, SERVER, UNSUPPORTED, INPUT, GONE, SECRETS, STORAGE }

/** What the mail engine reported. [message] is safe to show and never holds a password. */
class MailFailure(val kind: FailureKind, override val message: String) : Exception(message)
