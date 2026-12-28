package com.bemail.feature.compose

import com.bemail.core.model.StyleSpan
import com.bemail.core.model.TextStyleKind

/** Bold, italic and underline kept as ranges beside the plain text. */
object RichText {
    /** Moves [spans] to follow an edit that turned [old] into [new]. Text typed inside a span takes its style. */
    fun adjust(old: String, new: String, spans: List<StyleSpan>): List<StyleSpan> {
        if (old == new) return spans
        var prefix = 0
        val max = minOf(old.length, new.length)
        while (prefix < max && old[prefix] == new[prefix]) prefix++
        var suffix = 0
        while (suffix < max - prefix && old[old.length - 1 - suffix] == new[new.length - 1 - suffix]) suffix++
        val removedEnd = old.length - suffix
        val insertedEnd = new.length - suffix
        val delta = new.length - old.length

        fun start(i: Int) = when {
            i < prefix -> i
            i >= removedEnd -> i + delta
            else -> insertedEnd
        }
        fun end(i: Int) = when {
            i <= prefix -> i
            i >= removedEnd -> i + delta
            else -> prefix
        }
        return spans.mapNotNull {
            val s = start(it.start)
            val e = end(it.end)
            if (e > s) it.copy(start = s, end = e) else null
        }
    }

    /** Adds [style] to [start, end), or removes it if the whole range already has it. */
    fun toggle(spans: List<StyleSpan>, start: Int, end: Int, style: TextStyleKind): List<StyleSpan> {
        if (end <= start) return spans
        val same = spans.filter { it.style == style }.sortedBy { it.start }
        val others = spans.filter { it.style != style }
        val covered = same.any { it.start <= start && it.end >= end }
        val result = if (covered) {
            same.flatMap {
                if (it.end <= start || it.start >= end) {
                    listOf(it)
                } else {
                    listOfNotNull(
                        it.copy(end = start).takeIf { s -> s.end > s.start },
                        it.copy(start = end).takeIf { s -> s.end > s.start },
                    )
                }
            }
        } else {
            var from = start
            var to = end
            val apart = same.filter {
                val touches = it.start <= to && it.end >= from
                if (touches) {
                    from = minOf(from, it.start)
                    to = maxOf(to, it.end)
                }
                !touches
            }
            apart + StyleSpan(from, to, style)
        }
        return others + result
    }

    private const val BULLET = "• "

    /** Puts a bullet on the line holding [cursor], or takes it away. Returns the text and the new cursor. */
    fun toggleBullet(text: String, cursor: Int): Pair<String, Int> {
        val lineStart = if (cursor <= 0) 0 else text.lastIndexOf('\n', cursor - 1) + 1
        return if (text.startsWith(BULLET, lineStart)) {
            text.removeRange(lineStart, lineStart + BULLET.length) to maxOf(lineStart, cursor - BULLET.length)
        } else {
            text.substring(0, lineStart) + BULLET + text.substring(lineStart) to cursor + BULLET.length
        }
    }
}
