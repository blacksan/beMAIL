package com.bemail.feature.inbox

import com.bemail.core.testing.SampleMailRepository
import com.bemail.core.testing.InMemoryDraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.component.fittingChips
import com.bemail.core.model.MailList
import com.bemail.core.model.MailQuery
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.MessageSummary
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** A large mailbox that records which rows were asked for. */
private class Large(private val sample: MailRepository) : MailRepository by sample {
    val asked = mutableListOf<List<String>>()

    override fun observeList(query: MailQuery, todayFrom: Instant): Flow<MailList> =
        flowOf(MailList(List(100_000) { it.toString() }, today = 3))

    override suspend fun rows(ids: List<String>): List<MessageSummary> {
        asked += ids.toList()
        return emptyList()
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class MailListViewModelTest {
    private val dispatcher = UnconfinedTestDispatcher()
    private val clock = Clock.fixed(Instant.parse("2026-03-09T18:03:00Z"), ZoneOffset.UTC)

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.sample() = SampleMailRepository(clock, backgroundScope, InMemoryDraftRepository())

    private fun TestScope.viewModel(repository: MailRepository = sample()): MailListViewModel {
        val vm = MailListViewModel(MailboxQuery.AllInboxes, repository, clock, Messenger(), backgroundScope)
        backgroundScope.launch { vm.state.collect() }
        return vm
    }

    @Test
    fun sectionsAndSubtitle() = runTest(dispatcher) {
        val state = viewModel().state.value
        assertEquals("4 accounts · 2 unread", state.subtitle)
        assertEquals(listOf("m1", "m2", "m3", "m4"), state.ids.take(state.today))
        assertTrue(state.ids.size > state.today)
        assertEquals("Achieng Otieno", state.rows.getValue("m1").from.name)
    }

    @Test
    fun filtersAndSearch() = runTest(dispatcher) {
        val vm = viewModel()
        vm.setFilter(FILTER_UNREAD)
        assertEquals(listOf("m1", "m2"), vm.state.value.ids)
        vm.setFilter(accountFilter("work"))
        assertTrue(vm.state.value.ids.all { vm.state.value.rows[it] != null || it.isNotEmpty() })
        vm.setFilter(FILTER_ALL)
        vm.setSearching(true)
        vm.setQuery("choir")
        assertEquals(listOf("m7"), vm.state.value.ids)
    }

    @Test
    fun archiveRemovesFromTheList() = runTest(dispatcher) {
        val vm = viewModel()
        vm.archive("m1")
        assertEquals("m2", vm.state.value.ids.first())
    }

    @Test
    fun onlyTheRowsNearTheScreenAreRead() = runTest(dispatcher) {
        val repository = Large(sample())
        val vm = viewModel(repository)
        assertEquals(100_000, vm.state.value.ids.size)
        vm.onVisible(5_000, 5_012)
        assertTrue(repository.asked.all { it.size <= 140 })
        assertEquals("4960", repository.asked.last().first())
        assertEquals("5052", repository.asked.last().last())
    }

    @Test
    fun aRefreshThatEndsAtOnceStillShowsForAMoment() = runTest(dispatcher) {
        var checks = 0
        val sample = sample()
        val vm = viewModel(object : MailRepository by sample {
            override suspend fun refresh(): String? {
                checks++
                return null
            }
        })
        vm.refresh()
        assertTrue(vm.state.value.refreshing)
        // A second pull meanwhile starts nothing.
        vm.refresh()
        assertEquals(1, checks)
        advanceTimeBy(MIN_REFRESH_MILLIS - 1)
        assertTrue(vm.state.value.refreshing)
        advanceTimeBy(2)
        assertFalse(vm.state.value.refreshing)
    }

    @Test
    fun aRefreshShowsForAsLongAsItRuns() = runTest(dispatcher) {
        val done = CompletableDeferred<String?>()
        val sample = sample()
        val vm = viewModel(object : MailRepository by sample {
            override suspend fun refresh(): String? = done.await()
        })
        vm.refresh()
        advanceTimeBy(2_000)
        assertTrue(vm.state.value.refreshing)
        done.complete(null)
        assertFalse(vm.state.value.refreshing)
    }

    @Test
    fun aRefreshThatNeverEndsShowsForFiveSeconds() = runTest(dispatcher) {
        val done = CompletableDeferred<String?>()
        val sample = sample()
        val vm = viewModel(object : MailRepository by sample {
            override suspend fun refresh(): String? = done.await()
        })
        vm.refresh()
        advanceTimeBy(MAX_REFRESH_MILLIS - 1)
        assertTrue(vm.state.value.refreshing)
        advanceTimeBy(2)
        assertFalse(vm.state.value.refreshing)
        done.complete(null)
    }

    @Test
    fun chipsThatDoNotFitGoIntoMore() {
        assertEquals(listOf(0, 1, 2), fittingChips(listOf(50, 50, 50), 0, 60, 8, 200))
        assertEquals(listOf(0, 1), fittingChips(listOf(50, 50, 50, 50), 0, 60, 8, 200))
        // The selected chip is always on the row.
        assertEquals(listOf(0, 3), fittingChips(listOf(50, 50, 50, 50), 3, 60, 8, 200))
    }
}
