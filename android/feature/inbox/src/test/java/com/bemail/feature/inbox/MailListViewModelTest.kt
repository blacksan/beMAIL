package com.bemail.feature.inbox

import com.bemail.core.data.DemoMailRepository
import com.bemail.core.data.InMemoryDraftRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.MailboxQuery
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class MailListViewModelTest {
    private val dispatcher = UnconfinedTestDispatcher()
    private val clock = Clock.fixed(Instant.parse("2026-03-09T18:03:00Z"), ZoneOffset.UTC)

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.viewModel(): MailListViewModel {
        val repository = DemoMailRepository(clock, backgroundScope, InMemoryDraftRepository())
        val vm = MailListViewModel(MailboxQuery.AllInboxes, repository, clock, Messenger())
        backgroundScope.launch { vm.state.collect() }
        return vm
    }

    private fun MailListViewModel.ids() = state.value.sections.flatMap { it.rows }.map { it.id }

    @Test
    fun sectionsAndSubtitle() = runTest(dispatcher) {
        val vm = viewModel()
        assertEquals("4 accounts · 2 unread", vm.state.value.subtitle)
        assertEquals(listOf("Today", "Earlier"), vm.state.value.sections.map { it.title })
        assertEquals(listOf("m1", "m2", "m3", "m4"), vm.state.value.sections.first().rows.map { it.id })
    }

    @Test
    fun filtersAndSearch() = runTest(dispatcher) {
        val vm = viewModel()
        vm.setFilter(InboxFilter.UNREAD)
        assertEquals(listOf("m1", "m2"), vm.ids())
        vm.setFilter(InboxFilter.ALL)
        vm.setSearching(true)
        vm.setQuery("choir")
        assertEquals(listOf("m7"), vm.ids())
    }

    @Test
    fun archiveRemovesFromTheList() = runTest(dispatcher) {
        val vm = viewModel()
        vm.archive("m1")
        assertEquals("m2", vm.ids().first())
    }
}
