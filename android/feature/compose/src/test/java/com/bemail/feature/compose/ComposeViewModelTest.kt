package com.bemail.feature.compose

import com.bemail.core.data.AttachmentStaging
import com.bemail.core.testing.SampleMailRepository
import com.bemail.core.testing.InMemoryDraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.data.SendTicket
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.Address
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.Draft
import com.bemail.core.model.DraftAttachment
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MessageSummary
import java.io.File
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ComposeViewModelTest {
    private val dispatcher = UnconfinedTestDispatcher()
    private val clock = Clock.fixed(Instant.parse("2026-03-09T18:03:00Z"), ZoneOffset.UTC)
    private val drafts = InMemoryDraftRepository()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private val staging = object : AttachmentStaging {
        override suspend fun stage(uri: String): DraftAttachment =
            if (uri == "bad") throw MailFailure(FailureKind.INPUT, "That file cannot be read")
            else DraftAttachment(uri, 3, "/staged/$uri")

        override fun newFile(name: String) = File("/staged", name)
        override suspend fun clean(keep: Set<String>) {}
    }

    private fun TestScope.viewModel(
        args: ComposeArgs,
        repository: MailRepository = SampleMailRepository(clock, this, drafts),
    ) = ComposeViewModel(args, repository, drafts, staging, Messenger(), clock, this)

    /** An outbox that records or refuses. */
    private class Outbox(mail: MailRepository, var refuse: String? = null) : MailRepository by mail {
        val queued = mutableListOf<Draft>()

        override suspend fun queueSend(draft: Draft): SendTicket {
            refuse?.let { throw MailFailure(FailureKind.STORAGE, it) }
            queued += draft
            return SendTicket(1, "e1")
        }
    }

    @Test
    fun replyIsPrefilledAndNotSavedUntilEdited() = runTest(dispatcher) {
        val vm = viewModel(ComposeArgs(ComposeMode.REPLY, "m1"))
        val draft = vm.state.value.draft!!
        assertEquals("Re: Venue photos for Saturday", draft.subject)
        assertEquals(listOf("achieng.otieno@example.com"), draft.to)
        assertEquals("personal", draft.accountId)
        vm.flush()
        advanceUntilIdle()
        assertNull(drafts.get("reply-m1"))
    }

    @Test
    fun draftIsKeptOnLeaving() = runTest(dispatcher) {
        val vm = viewModel(ComposeArgs(ComposeMode.NEW))
        vm.update { it.copy(subject = "Plans") }
        vm.flush()
        advanceUntilIdle()
        assertEquals("Plans", drafts.get("new")?.subject)
    }

    @Test
    fun sendNeedsAValidRecipient() = runTest(dispatcher) {
        val vm = viewModel(ComposeArgs(ComposeMode.NEW))
        vm.send {}
        assertNotNull(vm.state.value.error)
        vm.type(Field.TO, "not-an-address")
        vm.send {}
        assertFalse(vm.state.value.closed)
        vm.type(Field.TO, "a@example.com,")
        assertEquals(listOf("a@example.com"), vm.state.value.draft!!.to)
        vm.send {}
        advanceUntilIdle()
        assertTrue(vm.state.value.closed)
        assertNull(drafts.get("new"))
    }

    @Test
    fun aRefusedSendStaysOnScreenWithTheReason() = runTest(dispatcher) {
        val outbox = Outbox(SampleMailRepository(clock, this, drafts), refuse = "No space left")
        val vm = viewModel(ComposeArgs(ComposeMode.NEW), outbox)
        vm.type(Field.TO, "a@example.com,")
        vm.send {}
        advanceUntilIdle()
        assertFalse(vm.state.value.closed)
        assertEquals("No space left", vm.state.value.error)
        assertEquals(listOf("a@example.com"), vm.state.value.draft!!.to)
    }

    @Test
    fun aMessageThatMayHaveBeenSentIsAskedAbout() = runTest(dispatcher) {
        drafts.save(Draft(id = "e7", accountId = "personal", to = listOf("a@example.com"), maybeSent = true))
        val outbox = Outbox(SampleMailRepository(clock, this, drafts))
        val vm = viewModel(ComposeArgs(ComposeMode.NEW, draftId = "e7"), outbox)
        vm.send {}
        advanceUntilIdle()
        assertTrue(vm.state.value.confirmResend)
        assertTrue(outbox.queued.isEmpty())
        vm.confirmResend(false) {}
        assertTrue(outbox.queued.isEmpty())
        vm.send {}
        vm.confirmResend(true) {}
        advanceUntilIdle()
        assertEquals(1, outbox.queued.size)
    }

    @Test
    fun aFileThatCannotBeReadIsReported() = runTest(dispatcher) {
        val vm = viewModel(ComposeArgs(ComposeMode.NEW))
        vm.attachFrom(listOf("a.pdf", "bad"))
        advanceUntilIdle()
        assertEquals(listOf("a.pdf"), vm.state.value.draft!!.attachments.map { it.name })
        assertEquals("That file cannot be read", vm.state.value.error)
    }

    /** Answers from [people], slowly when asked about "b". */
    private class Book(mail: MailRepository, private val people: List<String>) : MailRepository by mail {
        val asked = mutableListOf<String>()

        override suspend fun suggest(prefix: String): List<Address> {
            asked += prefix
            if (prefix == "b") delay(1_000)
            return people.filter { it.startsWith(prefix) }.map { Address(it, it) }
        }
    }

    private fun ComposeViewModel.offered() = state.value.suggestions?.people?.map { it.email }

    private val people = (1..8).map { "brian$it@example.com" } + "bea@example.com"

    @Test
    fun suggestionsWaitForAPauseInTyping() = runTest(dispatcher) {
        val book = Book(SampleMailRepository(clock, this, drafts), people)
        val vm = viewModel(ComposeArgs(ComposeMode.NEW), book)
        vm.type(Field.TO, "br")
        advanceTimeBy(SUGGEST_DELAY_MS / 2)
        vm.type(Field.TO, "bri")
        advanceUntilIdle()
        assertEquals(listOf("bri"), book.asked)
        assertEquals((1..5).map { "brian$it@example.com" }, vm.offered())
        vm.type(Field.TO, "")
        assertNull(vm.state.value.suggestions)
    }

    @Test
    fun onlyTheLatestWordsAreAnswered() = runTest(dispatcher) {
        val vm = viewModel(ComposeArgs(ComposeMode.NEW), Book(SampleMailRepository(clock, this, drafts), people))
        vm.type(Field.TO, "b")
        advanceTimeBy(SUGGEST_DELAY_MS * 2)
        vm.type(Field.TO, "be")
        advanceUntilIdle()
        assertEquals(listOf("bea@example.com"), vm.offered())
        vm.type(Field.TO, "b")
        advanceTimeBy(SUGGEST_DELAY_MS * 2)
        vm.type(Field.TO, "")
        advanceUntilIdle()
        assertNull(vm.state.value.suggestions)
    }

    @Test
    fun theChosenOneBecomesAChipAndIsNotOfferedAgain() = runTest(dispatcher) {
        val vm = viewModel(ComposeArgs(ComposeMode.NEW), Book(SampleMailRepository(clock, this, drafts), people))
        vm.type(Field.TO, "be")
        advanceUntilIdle()
        vm.choose(Field.TO, vm.state.value.suggestions!!.people.single())
        assertEquals(listOf("bea@example.com"), vm.state.value.draft!!.to)
        assertEquals("", vm.state.value.draft!!.toInput)
        assertNull(vm.state.value.suggestions)
        vm.type(Field.CC, "be")
        advanceUntilIdle()
        assertEquals(emptyList<String>(), vm.offered())
    }

    /** The server knows [staff]; the mail knows [people]. */
    private inner class Office(mail: MailRepository, private val staff: List<Address>) : MailRepository by mail {
        val asked = mutableListOf<String>()

        override suspend fun suggest(prefix: String) = people.filter { it.startsWith(prefix) }.take(2).map { Address(it, it) }

        override suspend fun searchDirectory(accountId: String, text: String): List<Address> {
            asked += text
            delay(500)
            return staff.filter { it.name.contains(text, ignoreCase = true) }
        }
    }

    private val staff = listOf(
        Address("Brian One", "BRIAN1@example.com"),
        Address("Michael Brian", "michael@office.test"),
        Address("Brianna", "brianna@office.test"),
    )

    @Test
    fun theDirectoryFollowsThePeopleFromTheMail() = runTest(dispatcher) {
        val office = Office(SampleMailRepository(clock, this, drafts), staff)
        val vm = ComposeViewModel(
            ComposeArgs(ComposeMode.NEW), office, drafts, staging, Messenger(), clock, this, searchDirectory = { true },
        )
        val own = listOf("brian1@example.com", "brian2@example.com")
        vm.type(Field.TO, "br")
        advanceTimeBy(SUGGEST_DELAY_MS + 1)
        assertEquals(own, vm.offered())
        // Overtaken before the server was asked.
        vm.type(Field.TO, "bri")
        advanceUntilIdle()
        assertEquals(listOf("bri"), office.asked)
        assertEquals(own + "michael@office.test" + "brianna@office.test", vm.offered())
        // Those that still fit stay while the server is asked again.
        vm.type(Field.TO, "briann")
        advanceTimeBy(SUGGEST_DELAY_MS + 1)
        assertEquals(listOf("brianna@office.test"), vm.offered())
    }

    @Test
    fun theDirectoryIsNotAskedWhenTurnedOff() = runTest(dispatcher) {
        val office = Office(SampleMailRepository(clock, this, drafts), staff)
        val vm = viewModel(ComposeArgs(ComposeMode.NEW), office)
        vm.type(Field.TO, "bri")
        advanceUntilIdle()
        assertEquals(emptyList<String>(), office.asked)
    }

    @Test
    fun replyAllLeavesOutTheOwnAddress() {
        val source = MailMessage(
            summary = MessageSummary(
                "1", "a", "", "c", Address("Sam", "sam@example.com"), "s", "", Instant.EPOCH, false, false, false,
            ),
            to = listOf(Address("Me", "me@example.com"), Address("Kim", "kim@example.com")),
            cc = listOf(Address("Lee", "lee@example.com"), Address("Sam", "SAM@example.com")),
            bodyText = "",
        )
        assertEquals(
            listOf("sam@example.com", "kim@example.com") to listOf("lee@example.com"),
            replyRecipients(source, "me@example.com", all = true),
        )
        assertEquals(listOf("sam@example.com") to emptyList<String>(), replyRecipients(source, "me@example.com", all = false))
    }
}
