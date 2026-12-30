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
    private val number = Regex("(\\d{1,3})\\. ")

    private fun markerAt(text: String, at: Int): String =
        if (text.startsWith(BULLET, at)) BULLET else number.matchAt(text, at)?.value.orEmpty()

    private fun numberAt(text: String, at: Int): Int? = number.matchAt(text, at)?.groupValues?.get(1)?.toInt()

    private fun lineStart(text: String, at: Int) = if (at <= 0) 0 else text.lastIndexOf('\n', at - 1) + 1

    private fun nextLine(text: String, at: Int): Int? = text.indexOf('\n', at).takeIf { it >= 0 }?.plus(1)

    /** Text being changed in several places, with its styles and the selection kept in step. */
    data class Edit(val text: String, val spans: List<StyleSpan>, val start: Int, val end: Int) {
        internal fun replace(at: Int, length: Int, with: String): Edit {
            val after = at + length
            val delta = with.length - length
            fun later(p: Int) = if (p >= after) p + delta else if (p > at) at + with.length else p
            fun end(p: Int) = if (p > after || (p == after && length > 0)) p + delta else minOf(p, at)
            return Edit(
                text.replaceRange(at, after, with),
                spans.mapNotNull { span ->
                    span.copy(start = later(span.start), end = end(span.end)).takeIf { it.end > it.start }
                },
                later(start), later(end),
            )
        }

        /** The numbers from the line at [from] on follow the line before it. */
        internal fun renumber(from: Int?): Edit {
            var edit = this
            var at = from ?: return this
            var last = if (at == 0) 0 else numberAt(text, lineStart(text, at - 1)) ?: 0
            while (true) {
                val old = numberAt(edit.text, at) ?: return edit
                last++
                if (old != last) edit = edit.replace(at, old.toString().length, last.toString())
                at = nextLine(edit.text, at) ?: return edit
            }
        }
    }

    /** Makes the selected lines a bulleted or [numbered] list, or plain again if they all are one. */
    fun toggleList(text: String, spans: List<StyleSpan>, start: Int, end: Int, numbered: Boolean): Edit {
        fun wanted(marker: String) = marker.isNotEmpty() && (marker != BULLET) == numbered
        val first = lineStart(text, start)
        val starts = generateSequence(first) { nextLine(text, it) }.takeWhile { it <= end }.toList()
        val remove = starts.all { wanted(markerAt(text, it)) }
        var edit = Edit(text, spans, start, end)
        // From the last, so that the places of those before stay right.
        starts.asReversed().forEach { at ->
            val marker = markerAt(text, at)
            if (remove || !wanted(marker)) {
                edit = edit.replace(at, marker.length, if (remove) "" else if (numbered) "1. " else BULLET)
            }
        }
        var after: Int? = first
        if (remove || !numbered) repeat(starts.size) { after = after?.let { nextLine(edit.text, it) } }
        return edit.renumber(after)
    }

    /**
     * What a new line does in a list, once it was typed and the cursor is behind it: the next line gets its marker too, or
     * the list ends if the line had nothing but the marker. Null outside a list.
     */
    fun continueList(text: String, spans: List<StyleSpan>, cursor: Int): Edit? {
        if (cursor < 1 || text[cursor - 1] != '\n') return null
        val line = lineStart(text, cursor - 1)
        val marker = markerAt(text, line).ifEmpty { return null }
        val edit = Edit(text, spans, cursor, cursor)
        if (text.substring(line, cursor - 1).length <= marker.length) {
            return edit.replace(line, cursor - line, "").let { it.renumber(nextLine(it.text, line)) }
        }
        return edit.replace(cursor, 0, if (marker == BULLET) BULLET else "1. ").renumber(cursor)
    }
}
