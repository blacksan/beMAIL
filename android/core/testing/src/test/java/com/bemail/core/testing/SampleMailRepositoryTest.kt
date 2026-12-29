package com.bemail.core.testing

import com.bemail.core.data.SEND_UNDO_MILLIS
import com.bemail.core.model.Draft
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailQuery
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.Validation
import com.bemail.core.model.parseMailto
import com.bemail.core.model.safeFileName
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class SampleMailRepositoryTest {
    private val clock = Clock.fixed(Instant.parse("2026-03-09T18:03:00Z"), ZoneOffset.UTC)
    private val today = Instant.parse("2026-03-09T00:00:00Z")
    private val inboxes = MailQuery(MailboxQuery.AllInboxes)

    private val draft = Draft(id = "new", accountId = "work", to = listOf("a@example.com"), subject = "Hello", body = "Hi")

    @Test
    fun inboxesAreNewestFirstWithTwoUnread() = runTest {
        val repo = SampleMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        val list = repo.observeList(inboxes, today).first()
        val inbox = repo.rows(list.ids)
        assertTrue(inbox.size > 200)
        assertEquals("m1", inbox.first().id)
        assertEquals(2, inbox.count { it.unread })
        assertEquals(inbox.sortedByDescending { it.sentAt }, inbox)
        assertEquals(inbox.count { it.sentAt >= today }, list.today)
        assertEquals(3, repo.conversation("m1").size)
    }

    @Test
    fun archiveThenUndoRestoresTheMessage() = runTest {
        val repo = SampleMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        val undo = repo.move("m1", FolderRole.ARCHIVE)
        assertNotNull(undo)
        assertFalse("m1" in repo.observeList(inboxes, today).first().ids)
        repo.undo(undo!!)
        assertEquals("m1", repo.observeList(inboxes, today).first().ids.first())
    }

    @Test
    fun movingToWhereItIsDoesNothingAndDeletingIsFinal() = runTest {
        val repo = SampleMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        repo.move("m2", FolderRole.TRASH)
        assertNull(repo.move("m2", FolderRole.TRASH))
        repo.deleteForever("m2")
        assertNull(repo.message("m2"))
    }

    @Test
    fun sendIsDeliveredAfterTheUndoWindow() = runTest {
        val drafts = InMemoryDraftRepository()
        val repo = SampleMailRepository(clock, this, drafts)
        val ticket = repo.queueSend(draft)
        advanceTimeBy(SEND_UNDO_MILLIS - 100)
        assertNotNull(drafts.get("new"))
        advanceUntilIdle()
        assertNull(drafts.get("new"))
        val sent = repo.observeList(MailQuery(MailboxQuery.InFolder("work/sent")), today).first()
        assertTrue(repo.rows(sent.ids).any { it.subject == "Hello" })
        assertFalse(repo.cancelSend(ticket))
    }

    @Test
    fun undoneSendKeepsTheDraft() = runTest {
        val drafts = InMemoryDraftRepository()
        val repo = SampleMailRepository(clock, this, drafts)
        assertTrue(repo.cancelSend(repo.queueSend(draft)))
        advanceUntilIdle()
        assertEquals(draft, drafts.get("new"))
    }

    @Test
    fun validationRejectsBadInput() {
        assertTrue(Validation.isEmail("hello@example.org"))
        assertFalse(Validation.isEmail("hello@example"))
        assertFalse(Validation.isEmail("he llo@example.org"))
        assertTrue(Validation.isHost("imap.example.org"))
        assertFalse(Validation.isHost("imap example.org"))
        assertFalse(Validation.isHost("https://example.org"))
        assertTrue(Validation.isPort("993"))
        assertFalse(Validation.isPort("0"))
        assertFalse(Validation.isPort("70000"))
        assertEquals("example.org", Validation.domainOf(" Hello@Example.org "))
    }

    @Test
    fun mailtoReadsOnlyWhatIsSafe() {
        val r = parseMailto(
            "mailto:a@example.com,b+x@example.com?cc=c@example.com&subject=Hi%20there%0AX&body=1+1%3D2%0D%0Aok&attach=/etc/passwd",
        )!!
        assertEquals(listOf("a@example.com", "b+x@example.com"), r.to)
        assertEquals(listOf("c@example.com"), r.cc)
        assertEquals("Hi there X", r.subject)
        assertEquals("1+1=2\nok", r.body)
        assertTrue(r.attachments.isEmpty())
        assertNull(parseMailto("https://example.com"))
        assertEquals("é😀", parseMailto("mailto:?subject=%C3%A9😀")!!.subject)
    }

    @Test
    fun fileNamesCannotEscapeTheirFolder() {
        assertEquals("passwd", safeFileName("../../etc/passwd"))
        assertEquals("a_b.txt", safeFileName("a:b.txt"))
        assertEquals("attachment", safeFileName(".."))
        assertEquals("evilfdp.exe", safeFileName("evil\u202Efdp.exe"))
        assertTrue(safeFileName("é".repeat(300) + ".pdf").toByteArray().size <= 120)
    }
}
