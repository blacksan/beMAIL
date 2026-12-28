package com.bemail.core.model

/** The text and HTML that are sent for a draft: what was typed, with the quoted message after it. */
object MailText {
    private fun quoteHeading(draft: Draft, quote: Quote) =
        if (draft.mode == ComposeMode.FORWARD) "---------- Forwarded message ----------\nFrom: ${quote.author}\nDate: ${quote.time}"
        else "On ${quote.time}, ${quote.author} wrote:"

    private fun quoted(draft: Draft, quote: Quote): String =
        if (draft.mode == ComposeMode.FORWARD) quote.text.trimEnd()
        else quote.text.trimEnd().lineSequence().joinToString("\n") { if (it.startsWith(">")) ">$it" else "> $it" }

    fun plain(draft: Draft): String {
        val quote = draft.quote ?: return draft.body
        return "${draft.body}\n\n${quoteHeading(draft, quote)}\n${quoted(draft, quote)}\n"
    }

    private fun escape(text: String) = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;")

    private fun lines(text: String) = escape(text).replace("\n", "<br>\n")

    /** Null unless some formatting was used. */
    fun html(draft: Draft): String? {
        val spans = draft.spans.mapNotNull {
            val start = it.start.coerceIn(0, draft.body.length)
            val end = it.end.coerceIn(start, draft.body.length)
            if (end > start) it.copy(start = start, end = end) else null
        }
        if (spans.isEmpty()) return null
        val edges = (spans.flatMap { listOf(it.start, it.end) } + 0 + draft.body.length).distinct().sorted()
        val body = StringBuilder()
        for ((from, to) in edges.zipWithNext()) {
            var piece = lines(draft.body.substring(from, to))
            for (style in TextStyleKind.entries) {
                if (spans.any { it.style == style && it.start <= from && it.end >= to }) {
                    val tag = when (style) {
                        TextStyleKind.BOLD -> "b"
                        TextStyleKind.ITALIC -> "i"
                        TextStyleKind.UNDERLINE -> "u"
                    }
                    piece = "<$tag>$piece</$tag>"
                }
            }
            body.append(piece)
        }
        draft.quote?.let { quote ->
            body.append("<br>\n<br>\n").append(lines(quoteHeading(draft, quote))).append("<br>\n")
            body.append("<blockquote style=\"margin:0 0 0 .8ex;border-left:1px solid #ccc;padding-left:1ex\">")
                .append(lines(quote.text.trimEnd())).append("</blockquote>")
        }
        return "<!doctype html><html><head><meta charset=\"utf-8\"></head><body>$body</body></html>"
    }
}
