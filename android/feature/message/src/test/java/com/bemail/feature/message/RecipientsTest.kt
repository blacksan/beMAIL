package com.bemail.feature.message

import com.bemail.core.model.Address
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MessageSummary
import java.time.Instant
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RecipientsTest {
    private val me = Address("Me", "me@example.com")
    private val kim = Address("Kim", "kim@example.com")
    private val sam = Address("Sam", "sam@example.com")

    private fun mail(to: List<Address>, cc: List<Address> = emptyList(), replyTo: List<Address> = emptyList()) = MailMessage(
        MessageSummary("1", "a", "", "c", sam, "s", "", Instant.EPOCH, false, false, false),
        to = to, cc = cc, bodyText = "", replyTo = replyTo,
    )

    @Test
    fun aReplyToAllNeedsSomeoneElse() {
        assertFalse(hasOthers(mail(listOf(me)), "ME@example.com"))
        assertFalse(hasOthers(mail(listOf(me), cc = listOf(sam)), me.email))
        // One other is enough: the reply then goes to two.
        assertTrue(hasOthers(mail(listOf(me, kim)), me.email))
        assertTrue(hasOthers(mail(listOf(me), cc = listOf(kim)), me.email))
        // Replies go to the list anyway.
        assertFalse(hasOthers(mail(listOf(kim), replyTo = listOf(kim)), me.email))
    }
}
