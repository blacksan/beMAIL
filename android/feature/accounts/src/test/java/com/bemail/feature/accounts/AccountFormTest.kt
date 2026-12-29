package com.bemail.feature.accounts

import com.bemail.core.data.AccountManager
import com.bemail.core.model.Security
import com.bemail.core.testing.SampleMailRepository
import com.bemail.core.testing.InMemoryDraftRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.AddStage
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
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

@OptIn(ExperimentalCoroutinesApi::class)
class AccountFormViewModelTest {
    private val dispatcher = UnconfinedTestDispatcher()
    private val clock = Clock.fixed(Instant.parse("2026-03-09T18:03:00Z"), ZoneOffset.UTC)

    private class Manager(var failure: MailFailure? = null) : AccountManager {
        var added: AccountSetup? = null
        var password: ByteArray? = null
        var seen = ""
        var removed: String? = null
        var found: AccountSetup? = null

        override suspend fun discover(email: String) = found
        override suspend fun add(setup: AccountSetup, password: ByteArray, progress: (AddStage) -> Unit): String {
            progress(AddStage.INCOMING)
            this.password = password
            seen = password.toString(Charsets.UTF_8)
            failure?.let { throw it }
            added = setup
            return "1"
        }

        override suspend fun setup(id: String): AccountSetup = AccountForm().withEmail("a@example.org").toSetup()
        override suspend fun update(id: String, setup: AccountSetup, password: ByteArray?) {
            added = setup
            this.password = password
        }

        override suspend fun remove(id: String) {
            removed = id
        }

        override suspend fun storageBytes() = 0L
    }

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.viewModel(manager: Manager, id: String? = null) = AccountFormViewModel(
        manager, SampleMailRepository(clock, backgroundScope, InMemoryDraftRepository()), Messenger(), this, id,
    )

    @Test
    fun addsAndWipesThePassword() = runTest(dispatcher) {
        val manager = Manager()
        val vm = viewModel(manager)
        vm.edit { it.withEmail("new@example.org") }
        vm.connect("pw".toByteArray())
        assertEquals("pw", manager.seen)
        assertTrue(manager.password!!.all { it == 0.toByte() })
        assertEquals("imap.example.org", manager.added!!.incoming.host)
        assertEquals("new@example.org", manager.added!!.username)
        assertTrue(vm.state.value.done)
    }

    @Test
    fun showsTheEnginesReasonAndClaimsNothing() = runTest(dispatcher) {
        val vm = viewModel(Manager(MailFailure(FailureKind.PASSWORD, "The server refused the password")))
        vm.edit { it.withEmail("new@example.org") }
        val password = "pw".toByteArray()
        vm.connect(password)
        assertEquals("The server refused the password", vm.state.value.error)
        assertFalse(vm.state.value.done)
        assertFalse(vm.state.value.busy)
        assertTrue(password.all { it == 0.toByte() })
    }

    @Test
    fun aNewAccountNeedsAPasswordAndAnEditedOneDoesNot() = runTest(dispatcher) {
        val manager = Manager()
        val new = viewModel(manager)
        new.edit { it.withEmail("new@example.org") }
        new.connect(ByteArray(0))
        assertTrue(new.state.value.passwordError)
        assertNull(manager.added)
        val edit = viewModel(manager, "1")
        edit.connect(null)
        assertTrue(edit.state.value.done)
        assertNull(manager.password)
    }

    @Test
    fun discoveryFillsServersTheUserHasNotTyped() = runTest(dispatcher) {
        val manager = Manager()
        manager.found = AccountForm().withEmail("a@example.org").withServers("in.example.net", "out.example.net").toSetup()
        val vm = viewModel(manager)
        vm.edit { it.withEmail("a@example.org") }
        vm.discover()
        assertEquals("in.example.net", vm.state.value.form.incomingHost)
    }

    @Test
    fun theUsualOutgoingPortsChooseTheirEncryption() {
        assertEquals(Security.STARTTLS, AccountForm().withOutgoingPort("587").outgoingSecurity)
        assertEquals(Security.TLS, AccountForm().withOutgoingPort("587").withOutgoingPort("465").outgoingSecurity)
        assertEquals(Security.TLS, AccountForm().withOutgoingPort("2525").outgoingSecurity)
    }

    @Test
    fun passwordBytesDropOnlyTheGroupingOfAGmailAppPassword() {
        assertEquals("abcdefghijklmnop", passwordBytes("abcd efgh ijkl mnop", gmail = true).toString(Charsets.UTF_8))
        assertEquals("abcd efgh ijkl mnop", passwordBytes("abcd efgh ijkl mnop", gmail = false).toString(Charsets.UTF_8))
        assertEquals("a b é", passwordBytes("a b é", gmail = true).toString(Charsets.UTF_8))
    }
}
