package com.bemail.feature.compose

import com.bemail.core.data.DemoMailRepository
import com.bemail.core.data.InMemoryDraftRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.ComposeMode
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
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

    private fun TestScope.viewModel(args: ComposeArgs) = ComposeViewModel(
        args, DemoMailRepository(clock, this, drafts), drafts, Messenger(), clock, this,
    )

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
        assertFalse(vm.send {})
        assertNotNull(vm.state.value.error)
        vm.type(Field.TO, "not-an-address")
        assertFalse(vm.send {})
        vm.type(Field.TO, "a@example.com,")
        assertEquals(listOf("a@example.com"), vm.state.value.draft!!.to)
        assertTrue(vm.send {})
        advanceUntilIdle()
        assertNull(drafts.get("new"))
    }
}
