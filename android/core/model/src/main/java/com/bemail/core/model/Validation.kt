package com.bemail.core.model

/** Format checks only; whether an address or server exists is the mail engine's job. */
object Validation {
    private val email = Regex("^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?(?:\\.[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)+$")
    private val host = Regex("^[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?(?:\\.[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)+$")

    fun isEmail(value: String): Boolean = email.matches(value.trim())

    fun isHost(value: String): Boolean = host.matches(value.trim())

    fun isPort(value: String): Boolean = value.trim().toIntOrNull()?.let { it in 1..65535 } == true

    fun domainOf(address: String): String? = address.trim().takeIf(::isEmail)?.substringAfter('@')?.lowercase()
}
