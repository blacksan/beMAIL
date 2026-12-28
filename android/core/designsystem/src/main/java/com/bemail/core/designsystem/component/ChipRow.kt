package com.bemail.core.designsystem.component

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bemail.core.designsystem.icon.LineIcons

data class ChipItem(val key: String, val label: String)

/**
 * Which of the chips to show when they do not all fit in [available]: as many as fit beside the "More" chip, always
 * including [selected]. All of them when they fit.
 */
fun fittingChips(widths: List<Int>, selected: Int, moreWidth: Int, spacing: Int, available: Int): List<Int> {
    if (widths.sum() + spacing * (widths.size - 1).coerceAtLeast(0) <= available) return widths.indices.toList()
    var used = moreWidth
    if (selected in widths.indices) used += widths[selected] + spacing
    val shown = mutableListOf<Int>()
    for (i in widths.indices) {
        if (i == selected) continue
        if (used + widths[i] + spacing > available) break
        used += widths[i] + spacing
        shown += i
    }
    if (selected in widths.indices) shown += selected
    return shown.sorted()
}

/** Filter chips on one line that are never cut off: those that do not fit are in a "More" menu. */
@Composable
fun ChipRow(chips: List<ChipItem>, selected: String, onSelect: (String) -> Unit, modifier: Modifier = Modifier) {
    var open by remember { mutableStateOf(false) }
    SubcomposeLayout(modifier) { constraints ->
        val free = Constraints()
        val spacing = 8.dp.roundToPx()
        val widths = subcompose("measure") {
            chips.forEach { PillChip(it.label, it.key == selected, {}) }
            PillChip("More", false, {}, trailing = LineIcons.Down)
        }.map { it.measure(free).width }
        val chosen = fittingChips(widths.dropLast(1), chips.indexOfFirst { it.key == selected }, widths.last(), spacing, constraints.maxWidth)
        val rest = chips.filterIndexed { i, _ -> i !in chosen }
        val placed = subcompose("chips") {
            chosen.forEach { i ->
                val chip = chips[i]
                PillChip(chip.label, chip.key == selected, { onSelect(chip.key) })
            }
            if (rest.isNotEmpty()) {
                Box {
                    PillChip("More", false, { open = true }, trailing = LineIcons.Down)
                    DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                        rest.forEach { chip ->
                            DropdownMenuItem(
                                text = { Text(chip.label) },
                                onClick = {
                                    open = false
                                    onSelect(chip.key)
                                },
                            )
                        }
                    }
                }
            }
        }
        // A name longer than the whole row is shortened with an ellipsis.
        var left = constraints.maxWidth
        val placeables = placed.map { m ->
            m.measure(Constraints(maxWidth = left.coerceAtLeast(0))).also { left -= it.width + spacing }
        }
        val height = placeables.maxOfOrNull { it.height } ?: 0
        layout(constraints.maxWidth, height) {
            var x = 0
            placeables.forEach {
                it.placeRelative(x, (height - it.height) / 2)
                x += it.width + spacing
            }
        }
    }
}
