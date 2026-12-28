package com.bemail.feature.inbox

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.cardSlice
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.ui.MessageRow
import com.bemail.core.ui.MessageRowModel
import kotlinx.coroutines.flow.filter

internal class RowActions(
    val open: (String) -> Unit,
    val archive: (String) -> Unit,
    val delete: (String) -> Unit,
)

/**
 * Today and Earlier, each one card built from lazy rows. The list holds every id, but a row is only filled in once it
 * has been read, which is as it comes near the screen.
 */
internal fun LazyListScope.mailSections(state: MailListState, selectedId: String?, actions: RowActions) {
    section("Today", 0, state.today, state, selectedId, actions)
    section("Earlier", state.today, state.ids.size, state, selectedId, actions)
}

private fun LazyListScope.section(
    title: String,
    from: Int,
    to: Int,
    state: MailListState,
    selectedId: String?,
    actions: RowActions,
) {
    if (to <= from) return
    item(key = "label-$title", contentType = "label") { SectionLabel(title) }
    items(count = to - from, key = { state.ids[from + it] }, contentType = { "message" }) { i ->
        val id = state.ids[from + i]
        val first = i == 0
        val last = i == to - from - 1
        Column(Modifier.padding(horizontal = 16.dp).cardSlice(first, last)) {
            if (first) Spacer(Modifier.height(4.dp)) else RowDivider()
            val row = state.rows[id]
            if (row == null) Box(Modifier.fillMaxWidth().heightIn(min = 76.dp)) else SwipeRow(row, row.id == selectedId, actions)
            if (last) Spacer(Modifier.height(4.dp))
        }
    }
}

@Composable
private fun SwipeRow(row: MessageRowModel, selected: Boolean, actions: RowActions) {
    val state = rememberSwipeToDismissBoxState()
    val current by rememberUpdatedState(actions)
    LaunchedEffect(state, row.id) {
        snapshotFlow { state.currentValue }.filter { it != SwipeToDismissBoxValue.Settled }.collect { value ->
            // Back to rest first, so an undone row does not return already swiped away.
            state.snapTo(SwipeToDismissBoxValue.Settled)
            if (value == SwipeToDismissBoxValue.StartToEnd) current.archive(row.id) else current.delete(row.id)
        }
    }
    SwipeToDismissBox(
        state = state,
        backgroundContent = { SwipeBackground(state.dismissDirection) },
        modifier = Modifier.semantics {
            customActions = listOf(
                CustomAccessibilityAction("Archive") { current.archive(row.id); true },
                CustomAccessibilityAction("Delete") { current.delete(row.id); true },
            )
        },
    ) {
        Box(Modifier.background(MaterialTheme.colorScheme.surfaceContainerLow)) {
            MessageRow(row, onClick = { current.open(row.id) }, selected = selected)
        }
    }
}

@Composable
private fun SwipeBackground(direction: SwipeToDismissBoxValue) {
    if (direction == SwipeToDismissBoxValue.Settled) return
    val archive = direction == SwipeToDismissBoxValue.StartToEnd
    val color = if (archive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error
    Row(
        Modifier.fillMaxSize().background(color.copy(alpha = 0.18f)).padding(horizontal = 28.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp, if (archive) Alignment.Start else Alignment.End),
    ) {
        Icon(if (archive) BeIcons.Archive else BeIcons.Trash, contentDescription = null, tint = color)
        Text(if (archive) "Archive" else "Delete", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurface)
    }
}
