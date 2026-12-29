package com.bemail.core.designsystem.component

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bemail.core.designsystem.theme.AppTheme

data class NavItem(val label: String, val icon: ImageVector)

private const val MOVE_MS = 450
private const val FADE_MS = 220

/** Space the phone bottom bar takes above the gesture inset. */
val FloatingNavBarSpace = 96.dp

/** Floating pill tab bar: only the selected tab shows its label. */
@Composable
fun FloatingNavBar(items: List<NavItem>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    FloatingPill(
        modifier
            .navigationBarsPadding()
            .padding(start = 12.dp, end = 12.dp, bottom = 18.dp)
            .selectableGroup(),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            items.forEachIndexed { i, item ->
                val on = i == selected
                PillTab(item, on, { onSelect(i) }, if (on) Modifier.weight(1f, fill = false) else Modifier)
            }
        }
    }
}

@Composable
private fun PillTab(item: NavItem, selected: Boolean, onClick: () -> Unit, modifier: Modifier) {
    val x = AppTheme.extended
    val bg by animateColorAsState(if (selected) x.selected else x.selected.copy(alpha = 0f), tween(FADE_MS), label = "tabBg")
    val fg by animateColorAsState(
        if (selected) x.onSelected else MaterialTheme.colorScheme.onSurfaceVariant,
        tween(FADE_MS),
        label = "tabFg",
    )
    Row(
        modifier
            .height(52.dp)
            .clip(CircleShape)
            .background(bg)
            .selectable(selected = selected, onClick = onClick, role = Role.Tab)
            .semantics { contentDescription = item.label }
            .padding(horizontal = if (selected) 14.dp else 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(item.icon, contentDescription = null, tint = fg, modifier = Modifier.size(28.dp))
        AnimatedVisibility(
            visible = selected,
            enter = expandHorizontally(tween(MOVE_MS, easing = OdinEasing), expandFrom = Alignment.Start) + fadeIn(tween(FADE_MS)),
            exit = shrinkHorizontally(tween(MOVE_MS, easing = OdinEasing), shrinkTowards = Alignment.Start) + fadeOut(tween(FADE_MS)),
        ) {
            val d = LocalDensity.current
            // The label must fit at 360 dp, so its font scale is capped.
            CompositionLocalProvider(LocalDensity provides Density(d.density, d.fontScale.coerceAtMost(1.15f))) {
                Text(
                    item.label,
                    style = MaterialTheme.typography.labelLarge.copy(fontSize = MaterialTheme.typography.bodyMedium.fontSize),
                    color = fg,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    autoSize = TextAutoSize.StepBased(minFontSize = 12.sp, maxFontSize = MaterialTheme.typography.bodyMedium.fontSize),
                    modifier = Modifier.padding(start = 6.dp).clearAndSetSemantics {},
                )
            }
        }
    }
}

/** Navigation rail for 600 dp and wider. */
@Composable
fun SideRail(items: List<NavItem>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    val x = AppTheme.extended
    Column(
        modifier
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(start = 12.dp, top = 10.dp, bottom = 12.dp)
            .fillMaxHeight()
            .width(88.dp)
            .background(x.bar, RoundedCornerShape(34.dp))
            .verticalScroll(rememberScrollState())
            .padding(8.dp)
            .selectableGroup(),
        verticalArrangement = Arrangement.spacedBy(4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        items.forEachIndexed { i, item ->
            val on = i == selected
            val fg = if (on) x.onSelected else MaterialTheme.colorScheme.onSurfaceVariant
            Column(
                Modifier
                    .width(72.dp)
                    .heightIn(min = 64.dp)
                    .clip(RoundedCornerShape(26.dp))
                    .background(if (on) x.selected else x.bar)
                    .selectable(selected = on, onClick = { onSelect(i) }, role = Role.Tab)
                    .padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Icon(item.icon, contentDescription = null, tint = fg, modifier = Modifier.size(26.dp))
                Text(item.label, style = MaterialTheme.typography.labelMedium, color = fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
