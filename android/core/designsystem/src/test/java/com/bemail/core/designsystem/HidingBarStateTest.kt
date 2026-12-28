package com.bemail.core.designsystem

import com.bemail.core.designsystem.component.HidingBarState
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HidingBarStateTest {
    private val state = HidingBarState(threshold = 8f)

    @Test
    fun hidesOnlyAfterTheTravelDown() {
        state.onScroll(-5f, atTop = false)
        assertTrue(state.visible)
        state.onScroll(-5f, atTop = false)
        assertFalse(state.visible)
    }

    @Test
    fun returnsOnScrollUp() {
        state.onScroll(-20f, atTop = false)
        state.onScroll(4f, atTop = false)
        assertFalse(state.visible)
        state.onScroll(4f, atTop = false)
        assertTrue(state.visible)
    }

    @Test
    fun jitterInBothDirectionsDoesNothing() {
        repeat(10) {
            state.onScroll(-5f, atTop = false)
            state.onScroll(5f, atTop = false)
        }
        assertTrue(state.visible)
    }

    @Test
    fun alwaysShownAtTheTop() {
        state.onScroll(-20f, atTop = false)
        state.onScroll(-1f, atTop = true)
        assertTrue(state.visible)
    }
}
