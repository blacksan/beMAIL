package com.bemail.core.data

import com.bemail.core.model.Draft
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.Validation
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
class DemoMailRepositoryTest {
    private val clock = Clock.fixed(Instant.parse("2026-03-09T18:03:00Z"), ZoneOffset.UTC)

    private val draft = Draft(id = "new", accountId = "work", to = listOf("a@example.com"), subject = "Hello", body = "Hi")

    @Test
    fun inboxesAreNewestFirstWithTwoUnread() = runTest {
        val repo = DemoMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        val inbox = repo.observeMessages(MailboxQuery.AllInboxes).first()
        assertTrue(inbox.size > 200)
        assertEquals("m1", inbox.first().id)
        assertEquals(2, inbox.count { it.unread })
        assertEquals(inbox.sortedByDescending { it.sentAt }, inbox)
        assertEquals(3, repo.observeConversation("m1").first().size)
    }

    @Test
    fun archiveThenUndoRestoresTheMessage() = runTest {
        val repo = DemoMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        val undo = repo.move("m1", FolderRole.ARCHIVE)
        assertNotNull(undo)
        assertFalse(repo.observeMessages(MailboxQuery.AllInboxes).first().any { it.id == "m1" })
        repo.undo(undo!!)
        assertEquals("m1", repo.observeMessages(MailboxQuery.AllInboxes).first().first().id)
    }

    @Test
    fun deletingFromTrashRemovesAndCanBeUndone() = runTest {
        val repo = DemoMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        repo.move("m2", FolderRole.TRASH)
        val undo = repo.move("m2", FolderRole.TRASH)!!
        assertNull(repo.observeMessage("m2").first())
        repo.undo(undo)
        assertEquals("work/trash", repo.observeMessage("m2").first()!!.summary.folderId)
    }

    @Test
    fun sendIsDeliveredAfterTheUndoWindow() = runTest {
        val drafts = InMemoryDraftRepository()
        val repo = DemoMailRepository(clock, this, drafts)
        repo.queueSend(draft)
        advanceTimeBy(SEND_UNDO_MILLIS - 100)
        assertNotNull(drafts.get("new"))
        advanceUntilIdle()
        assertNull(drafts.get("new"))
        assertTrue(repo.observeMessages(MailboxQuery.InFolder("work/sent")).first().any { it.subject == "Hello" })
        assertFalse(repo.cancelSend("new"))
    }

    @Test
    fun undoneSendKeepsTheDraft() = runTest {
        val drafts = InMemoryDraftRepository()
        val repo = DemoMailRepository(clock, this, drafts)
        repo.queueSend(draft)
        assertTrue(repo.cancelSend("new"))
        advanceUntilIdle()
        assertEquals(draft, drafts.get("new"))
        assertFalse(repo.observeMessages(MailboxQuery.InFolder("work/sent")).first().any { it.subject == "Hello" })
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
}
