package com.bemail.core.designsystem.component

import android.provider.Settings
import android.view.accessibility.AccessibilityManager
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs

const val BAR_MOTION_MS = 360
private val TRAVEL_BEFORE_REACTING = 8.dp

/**
 * Whether the floating header is showing. It hides after [threshold] pixels of scrolling down, returns after the same
 * travel up, and is always shown at the top of the list.
 */
@Stable
class HidingBarState(private val threshold: Float) {
    var visible by mutableStateOf(true)
        private set
    private var travel = 0f

    /** [deltaY] is the scroll the list consumed: negative when moving down the list. */
    fun onScroll(deltaY: Float, atTop: Boolean) {
        if (atTop) {
            show()
            return
        }
        if (deltaY == 0f) return
        if (travel != 0f && (travel < 0f) != (deltaY < 0f)) travel = 0f
        travel += deltaY
        if (abs(travel) >= threshold) {
            visible = travel > 0f
            travel = 0f
        }
    }

    fun show() {
        visible = true
        travel = 0f
    }
}

/** Extra space to keep free at the bottom of a screen (the floating tab bar), on top of the gesture inset. */
val LocalBottomBarSpace = compositionLocalOf { 0.dp }

@Composable
fun rememberTouchExploration(): Boolean {
    val manager = LocalContext.current.getSystemService(AccessibilityManager::class.java)
    var enabled by remember { mutableStateOf(manager?.isTouchExplorationEnabled == true) }
    DisposableEffect(manager) {
        val listener = AccessibilityManager.TouchExplorationStateChangeListener { enabled = it }
        manager?.addTouchExplorationStateChangeListener(listener)
        onDispose { manager?.removeTouchExplorationStateChangeListener(listener) }
    }
    return enabled
}

@Composable
private fun animationsDisabled(): Boolean {
    val resolver = LocalContext.current.contentResolver
    return remember { Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
}

/**
 * A scrolling screen under the floating header. The header overlays the list, so showing and hiding it never moves the
 * content. [content] receives the padding its list must use.
 */
@Composable
fun HidingTopBarScaffold(
    listState: LazyListState,
    topBar: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    extraBottom: Dp = 0.dp,
    pinned: Boolean = false,
    content: @Composable (PaddingValues) -> Unit,
) {
    val density = LocalDensity.current
    val state = remember(density) { HidingBarState(with(density) { TRAVEL_BEFORE_REACTING.toPx() }) }
    val connection = remember(state, listState) {
        object : NestedScrollConnection {
            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                state.onScroll(consumed.y, atTop = !listState.canScrollBackward)
                return Offset.Zero
            }
        }
    }
    LaunchedEffect(state, listState) {
        snapshotFlow { listState.canScrollBackward }.collect { if (!it) state.show() }
    }
    val touchExploration = rememberTouchExploration()
    val shown = pinned || touchExploration || state.visible
    val hidden by animateFloatAsState(
        targetValue = if (shown) 0f else 1f,
        animationSpec = if (animationsDisabled()) snap() else tween(BAR_MOTION_MS, easing = OdinEasing),
        label = "topBar",
    )
    var barHeight by remember { mutableIntStateOf(0) }
    val statusBar = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val top = if (barHeight > 0) with(density) { barHeight.toDp() } else statusBar + 86.dp
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() +
        LocalBottomBarSpace.current + extraBottom + 8.dp
    val page = MaterialTheme.colorScheme.background

    Box(modifier.fillMaxSize().background(page).nestedScroll(connection)) {
        content(PaddingValues(top = top, bottom = bottom))
        Box(
            Modifier
                .fillMaxWidth()
                .height(statusBar + 14.dp)
                .background(Brush.verticalGradient(0f to page, 0.55f to page, 1f to page.copy(alpha = 0f))),
        )
        Box(
            Modifier
                .align(Alignment.TopCenter)
                .onSizeChanged { barHeight = it.height }
                .onFocusChanged { if (it.hasFocus) state.show() }
                .graphicsLayer {
                    translationY = -hidden * size.height
                    alpha = 1f - hidden
                },
        ) { topBar() }
    }
}
