package com.bemail.core.model

/** What another app asked beMAIL to write. Nothing is sent without the user. */
data class ComposeRequest(
    val to: List<String> = emptyList(),
    val cc: List<String> = emptyList(),
    val bcc: List<String> = emptyList(),
    val subject: String = "",
    val body: String = "",
    /** Content to copy in as attachments, as URI strings. */
    val attachments: List<String> = emptyList(),
)

/** Percent decoding as in RFC 6068: a plus sign is a plus sign. */
private fun decode(text: String): String {
    val bytes = java.io.ByteArrayOutputStream()
    var i = 0
    while (i < text.length) {
        val hex = if (text[i] == '%' && i + 2 < text.length) text.substring(i + 1, i + 3).toIntOrNull(16) else null
        if (hex != null) {
            bytes.write(hex)
            i += 3
        } else {
            val step = Character.charCount(text.codePointAt(i))
            bytes.write(text.substring(i, i + step).toByteArray())
            i += step
        }
    }
    return String(bytes.toByteArray(), Charsets.UTF_8)
}

private fun addresses(text: String): List<String> =
    text.split(',', ';').map { it.trim().substringAfterLast('<').removeSuffix(">").trim() }.filter(Validation::isEmail)

/** A `mailto:` link. Only the recipients, subject and body are read; anything else, such as `attach`, is ignored. */
fun parseMailto(uri: String): ComposeRequest? {
    if (!uri.startsWith("mailto:", ignoreCase = true)) return null
    val rest = uri.substring(7).substringBefore('#')
    var request = ComposeRequest(to = addresses(decode(rest.substringBefore('?'))))
    for (field in rest.substringAfter('?', "").split('&')) {
        val value = decode(field.substringAfter('=', ""))
        request = when (decode(field.substringBefore('=')).lowercase()) {
            "to" -> request.copy(to = request.to + addresses(value))
            "cc" -> request.copy(cc = request.cc + addresses(value))
            "bcc" -> request.copy(bcc = request.bcc + addresses(value))
            "subject" -> request.copy(subject = value.replace('\r', ' ').replace('\n', ' '))
            "body" -> request.copy(body = value.replace("\r\n", "\n"))
            else -> request
        }
    }
    return request
}
