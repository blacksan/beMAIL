package com.bemail.app

import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.navigation3.scene.Scene
import com.bemail.core.designsystem.component.OdinEasing

/**
 * "Slide over": a new page slides in from the right on top of the old one, which drifts left and dims. Back is the
 * exact reverse, and a back swipe moves the pages with the finger. Dimming is the lower page fading towards the
 * black that lies behind the pages.
 */
const val PAGE_MOVE_MS = 200

/** As in EpubForge. */
private const val TAB_FADE_MS = 220
private const val DIMMED = 0.55f

/** How far the lower page drifts. */
private fun drift(width: Int) = -width * 26 / 100

internal fun <T : Any> openPage(isTab: (Scene<T>) -> Boolean): AnimatedContentTransitionScope<Scene<T>>.() -> ContentTransform = {
    if (isTab(initialState) && isTab(targetState)) {
        switchTab()
    } else {
        ContentTransform(
            targetContentEnter = slideInHorizontally(tween(PAGE_MOVE_MS, easing = OdinEasing)) { it },
            initialContentExit = slideOutHorizontally(tween(PAGE_MOVE_MS, easing = OdinEasing), ::drift) +
                fadeOut(tween(PAGE_MOVE_MS, easing = OdinEasing), targetAlpha = DIMMED),
            targetContentZIndex = 1f,
            sizeTransform = null,
        )
    }
}

internal fun <T : Any> closePage(isTab: (Scene<T>) -> Boolean): AnimatedContentTransitionScope<Scene<T>>.() -> ContentTransform = {
    if (isTab(initialState) && isTab(targetState)) leaveTab() else uncover(OdinEasing)
}

/** The system reports how far the finger has moved, so the pages follow it evenly. */
internal fun <T : Any> swipePageAway(): AnimatedContentTransitionScope<Scene<T>>.(Int) -> ContentTransform = { uncover(LinearEasing) }

private fun uncover(easing: Easing) = ContentTransform(
    targetContentEnter = slideInHorizontally(tween(PAGE_MOVE_MS, easing = easing), ::drift) +
        fadeIn(tween(PAGE_MOVE_MS, easing = easing), initialAlpha = DIMMED),
    initialContentExit = slideOutHorizontally(tween(PAGE_MOVE_MS, easing = easing)) { it },
    targetContentZIndex = -1f,
    sizeTransform = null,
)

/** Tabs are side by side, not on top of each other: the new one fades in over the old, which stays until it is covered. */
private fun switchTab() = ContentTransform(
    targetContentEnter = fadeIn(tween(TAB_FADE_MS)),
    initialContentExit = ExitTransition.KeepUntilTransitionsFinished,
    targetContentZIndex = 1f,
    sizeTransform = null,
)

/** Back to the first tab. It lies below the others, as the display puts pages that are returned to, so the old one fades. */
private fun leaveTab() = ContentTransform(
    targetContentEnter = EnterTransition.None,
    initialContentExit = fadeOut(tween(TAB_FADE_MS)),
    targetContentZIndex = -1f,
    sizeTransform = null,
)
