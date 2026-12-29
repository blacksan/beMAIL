package com.bemail.core.model

import java.io.ByteArrayOutputStream
import java.util.Base64
import java.util.zip.Deflater
import java.util.zip.DeflaterOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TransferCodeTest {
    private val imap = AccountSetup(
        email = "a.person@example.org",
        kind = AccountKind.IMAP,
        incoming = ServerSetup("mail.example.org", 993, Security.TLS),
        outgoing = ServerSetup("relay.example.org", 587, Security.STARTTLS),
        name = "Work é",
        displayName = "A Person",
    )
    private val pop = AccountSetup(
        email = "old@example.net",
        kind = AccountKind.POP3,
        incoming = ServerSetup("pop.example.net", 995, Security.TLS),
        outgoing = ServerSetup("smtp.example.net", 465, Security.TLS),
        username = "old-user",
        leaveOnServer = true,
        deleteAfterDays = 30,
        inAllInboxes = false,
    )

    private fun raw(json: String): String {
        val out = ByteArrayOutputStream()
        DeflaterOutputStream(out, Deflater(9, true)).use { it.write(json.toByteArray()) }
        return "BEMAIL1:" + Base64.getUrlEncoder().withoutPadding().encodeToString(out.toByteArray())
    }

    private fun account(host: String = "mail.example.org", port: String = "993", email: String = "a@example.org") =
        """{"a":[{"e":"$email","i":{"h":"$host","p":$port},"o":{"h":"smtp.example.org","p":465}}]}"""

    @Test
    fun everythingComesBack() {
        val sent = Transfer(listOf(imap, pop), Settings(ThemeMode.DARK, wallpaperColors = true, checkMinutes = 30))
        assertEquals(TransferCode.Result.Read(sent), TransferCode.decode(TransferCode.encode(sent)))
        assertEquals(TransferCode.Result.Read(Transfer(listOf(imap))), TransferCode.decode(TransferCode.encode(Transfer(listOf(imap)))))
    }

    @Test
    fun severalAccountsFitInOneCode() {
        val many = (1..6).map { imap.copy(email = "person$it@company$it.example.org", incoming = ServerSetup("mail.company$it.example.org", 993, Security.TLS)) }
        assertTrue(TransferCode.encode(Transfer(many, Settings())).length <= TransferCode.MAX_LENGTH)
    }

    @Test
    fun otherCodesAreToldApart() {
        assertEquals(TransferCode.Result.NotOurs, TransferCode.decode("https://example.org"))
        assertEquals(TransferCode.Result.NotOurs, TransferCode.decode(""))
        assertEquals(TransferCode.Result.Newer, TransferCode.decode("BEMAIL2:whatever"))
    }

    @Test
    fun whatCannotBeTrustedIsRefused() {
        assertTrue(TransferCode.decode(raw(account())) is TransferCode.Result.Read)
        val bad = listOf(
            "BEMAIL1:", "BEMAIL1:***", TransferCode.encode(Transfer(listOf(imap))).dropLast(12),
            raw("[]"), raw("{}"), raw(account(host = "evil host")), raw(account(host = "")), raw(account(port = "0")),
            raw(account(port = "70000")), raw(account(email = "nobody")),
            // Unpacks to far more than any real code.
            raw(account(email = "a".repeat(5_000_000))),
        )
        bad.forEach { assertEquals(it.take(60), TransferCode.Result.Damaged, TransferCode.decode(it)) }
    }

    @Test
    fun namesCannotHoldControlCharacters() {
        val json = """{"a":[{"e":"a@example.org","n":"x\r\ny","u":"\u0000","i":{"h":"mail.example.org","p":993},"o":{"h":"smtp.example.org","p":465}}]}"""
        val read = (TransferCode.decode(raw(json)) as TransferCode.Result.Read).transfer.accounts.single()
        assertEquals("xy", read.name)
        assertEquals("a@example.org", read.username)
    }
}
