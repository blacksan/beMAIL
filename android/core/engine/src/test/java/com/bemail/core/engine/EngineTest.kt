package com.bemail.core.engine

import com.bemail.core.testing.InMemoryDraftRepository
import com.bemail.core.engine.ffi.AccountKind as FfiAccountKind
import com.bemail.core.engine.ffi.ComposeKind
import com.bemail.core.engine.ffi.Draft as FfiDraft
import com.bemail.core.engine.ffi.MailCoreInterface
import com.bemail.core.engine.ffi.MailException
import com.bemail.core.engine.ffi.MessageList
import com.bemail.core.engine.ffi.SavedDraft
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.Draft
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import com.bemail.core.model.MailQuery
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.Security
import com.bemail.core.model.ServerSetup
import com.bemail.core.model.StyleSpan
import com.bemail.core.model.TextStyleKind
import java.lang.reflect.Proxy
import java.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The engine, as far as a test needs it: each call goes to [answer] by name; anything else fails. */
private fun fakeCore(answer: (name: String, args: List<Any?>) -> Any?): MailCoreInterface = Proxy.newProxyInstance(
    MailCoreInterface::class.java.classLoader,
    arrayOf(MailCoreInterface::class.java),
) { _, method, args -> answer(method.name.substringBefore('-'), args?.toList().orEmpty()) } as MailCoreInterface

private fun engine(core: MailCoreInterface) = MailEngine(Dispatchers.Unconfined) { core }

/** Keeps drafts the way the engine does: an id on first save, gone once deleted. */
private class Drafts {
    val saved = linkedMapOf<Long, FfiDraft>()
    private var next = 1L

    val core = fakeCore { name, args ->
        when (name) {
            "saveDraft" -> {
                val draft = args[0] as FfiDraft
                val id = draft.id ?: next++
                if (draft.id != null && id !in saved) throw MailException.NotFound("That item no longer exists")
                saved[id] = draft.copy(id = id)
                id
            }
            "drafts" -> saved.values.map { SavedDraft(it, null, false) }
            "deleteDraft" -> {
                saved.remove(args[0] as Long)
                Unit
            }
            "list" -> MessageList(emptyList(), 0u)
            else -> error("unexpected call $name")
        }
    }
}

class EngineTest {
    private val pop = AccountSetup(
        email = "a@example.org",
        kind = AccountKind.POP3,
        incoming = ServerSetup("pop.example.org", 995, Security.TLS),
        outgoing = ServerSetup("smtp.example.org", 587, Security.STARTTLS),
        name = "Old",
        leaveOnServer = true,
        deleteAfterDays = 30,
    )

    @Test
    fun accountSettingsSurviveTheRoundTrip() {
        val there = pop.toFfi(15)
        assertEquals(FfiAccountKind.POP3, there.kind)
        assertEquals(pop, there.toSetup())
        assertNull(pop.copy(kind = AccountKind.IMAP).toFfi(15).pop3)
        assertNull(pop.copy(leaveOnServer = false).toFfi(15).pop3!!.deleteAfterDays)
    }

    @Test
    fun aDraftCarriesItsFormattingAsHtml() {
        val draft = Draft("new", "3", to = listOf("b@example.org"), body = "hi <b>", spans = listOf(StyleSpan(0, 2, TextStyleKind.BOLD)))
        val ffi = draft.toFfi(null)
        assertEquals(3L, ffi.account)
        assertEquals(ComposeKind.NEW, ffi.kind)
        assertEquals("hi <b>", ffi.text)
        assertTrue(ffi.html!!.contains("<b>hi</b> &lt;b&gt;"))
    }

    @Test
    fun aWholeListIsIdsAndRowsAreReadOnlyWhenAsked() = runBlocking {
        val asked = mutableListOf<List<*>>()
        val core = fakeCore { name, args ->
            when (name) {
                "list" -> MessageList(List(100_000) { it.toLong() }, 2u)
                "rows" -> {
                    asked += args[0] as List<*>
                    emptyList<Any>()
                }
                else -> error("unexpected call $name")
            }
        }
        val engine = engine(core)
        val repository = EngineMailRepository(engine, EngineDraftRepository(engine, InMemoryDraftRepository()))
        val list = repository.observeList(MailQuery(MailboxQuery.AllInboxes), Instant.EPOCH).first()
        assertEquals(100_000, list.ids.size)
        assertEquals(2, list.today)
        assertTrue(asked.isEmpty())
        repository.rows(list.ids.subList(10, 13))
        assertEquals(listOf(listOf(10L, 11L, 12L)), asked)
    }

    @Test
    fun aNewRevisionIsReadAfterEveryEvent() = runBlocking {
        val engine = engine(fakeCore { name, _ -> error("unexpected call $name") })
        val first = engine.watch { it }.first()
        engine.onEvent(com.bemail.core.engine.ffi.MailEvent.DraftsChanged)
        assertTrue(engine.watch { it }.first() > first)
    }

    @Test
    fun engineErrorsKeepTheirTextAndKind() = runBlocking {
        val engine = MailEngine(Dispatchers.Unconfined) { throw MailException.Auth("The server did not accept this address and password") }
        val failure = try {
            engine.call { discover("a@example.org") }
            null
        } catch (e: MailFailure) {
            e
        }
        assertEquals(FailureKind.PASSWORD, failure!!.kind)
        assertEquals("The server did not accept this address and password", failure.message)
    }

    @Test
    fun draftsKeepTheirFormattingBesideTheEnginesCopy() = runBlocking {
        val fake = Drafts()
        val repository = EngineDraftRepository(engine(fake.core), InMemoryDraftRepository())
        val draft = Draft("new", "1", subject = "Plans", body = "soon", spans = listOf(StyleSpan(0, 4, TextStyleKind.ITALIC)))
        repository.save(draft)
        repository.save(draft.copy(body = "soon!"))
        assertEquals(1, fake.saved.size)
        val back = repository.get("new")
        assertNotNull(back)
        assertEquals(1L, back!!.engineId)
        assertEquals(1, back.spans.size)

        repository.delete("new")
        assertTrue(fake.saved.isEmpty())
        assertNull(repository.get("new"))
    }

    @Test
    fun aDraftChangedByTheEngineWinsOverTheSideRecord() = runBlocking {
        val fake = Drafts()
        val repository = EngineDraftRepository(engine(fake.core), InMemoryDraftRepository())
        repository.save(Draft("new", "1", subject = "Plans", body = "old"))
        fake.saved[1L] = fake.saved.getValue(1L).copy(text = "changed elsewhere")
        val drafts = repository.observeDrafts().first()
        assertEquals(listOf("changed elsewhere"), drafts.map { it.body })
    }

    @Test
    fun aRefreshWaitsOnlyForTheLists() = runBlocking {
        var finished = true
        val engine = engine(
            fakeCore { name, _ ->
                when (name) {
                    // Anything slower, such as "check", fails the test.
                    "refresh" -> finished
                    "accounts" -> emptyList<Any>()
                    else -> error("unexpected call $name")
                }
            },
        )
        val repository = EngineMailRepository(engine, EngineDraftRepository(engine, InMemoryDraftRepository()))
        assertNull(repository.refresh())
        finished = false
        assertEquals("Still checking. New mail will appear as it arrives.", repository.refresh())
    }

    @Test
    fun onlyContentOfOtherAppsMayBeAttached() {
        assertTrue(mayAttach("content", "media", "com.bemail.app"))
        assertFalse(mayAttach("file", null, "com.bemail.app"))
        assertFalse(mayAttach("content", "com.bemail.app.files", "com.bemail.app"))
        assertFalse(mayAttach("content", "0@com.bemail.app.files", "com.bemail.app"))
    }
}
