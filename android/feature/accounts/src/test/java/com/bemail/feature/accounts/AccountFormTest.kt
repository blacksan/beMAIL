package com.bemail.feature.accounts

import com.bemail.core.model.AccountKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AccountFormTest {
    @Test
    fun suggestsServersAndFollowsTheProtocol() {
        val imap = AccountForm().withEmail("hello@example.org")
        assertEquals("imap.example.org", imap.incomingHost)
        assertEquals("smtp.example.org", imap.outgoingHost)
        assertTrue(imap.isValid)
        val pop = imap.withProtocol(AccountKind.POP3)
        assertEquals("pop.example.org", pop.incomingHost)
        assertEquals("995", pop.incomingPort)
    }

    @Test
    fun keepsWhatTheUserTyped() {
        val form = AccountForm().withEmail("a@example.org").withServers(incomingHost = "mail.example.net")
        assertEquals("mail.example.net", form.withEmail("b@example.com").incomingHost)
    }

    @Test
    fun errorsShowOnlyAfterSubmitting() {
        val empty = AccountForm()
        assertFalse(empty.emailError)
        assertFalse(empty.isValid)
        assertTrue(empty.copy(submitted = true).emailError)
        assertTrue(empty.copy(submitted = true).incomingHostError)
    }
}
