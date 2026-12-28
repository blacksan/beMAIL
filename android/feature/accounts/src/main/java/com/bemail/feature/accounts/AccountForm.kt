package com.bemail.feature.accounts

import com.bemail.core.model.AccountKind
import com.bemail.core.model.Validation

/**
 * The "Other account" form. There is deliberately no password here: this version never asks for, holds or stores one.
 */
data class AccountForm(
    val protocol: AccountKind = AccountKind.IMAP,
    val email: String = "",
    val incomingHost: String = "",
    val incomingPort: String = "993",
    val outgoingHost: String = "",
    val outgoingPort: String = "465",
    /** Whether the server fields still hold our suggestion, so a new address may replace it. */
    val suggested: Boolean = true,
    val submitted: Boolean = false,
) {
    val emailError get() = submitted && !Validation.isEmail(email)
    val incomingHostError get() = submitted && !Validation.isHost(incomingHost)
    val incomingPortError get() = submitted && !Validation.isPort(incomingPort)
    val outgoingHostError get() = submitted && !Validation.isHost(outgoingHost)
    val outgoingPortError get() = submitted && !Validation.isPort(outgoingPort)

    val isValid: Boolean
        get() = Validation.isEmail(email) && Validation.isHost(incomingHost) && Validation.isPort(incomingPort) &&
            Validation.isHost(outgoingHost) && Validation.isPort(outgoingPort)

    /** The domain the server suggestion was made for, if one is showing. */
    val suggestionDomain: String? get() = Validation.domainOf(email).takeIf { suggested }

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
        val port = if (value == AccountKind.POP3) "995" else "993"
        val standard = incomingPort == "993" || incomingPort == "995"
        return copy(protocol = value, incomingPort = if (standard) port else incomingPort).suggest()
    }

    fun withServers(
        incomingHost: String = this.incomingHost,
        outgoingHost: String = this.outgoingHost,
    ) = copy(incomingHost = incomingHost, outgoingHost = outgoingHost, suggested = false)
}
