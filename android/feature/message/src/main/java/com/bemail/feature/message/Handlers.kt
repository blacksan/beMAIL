package com.bemail.feature.message

import com.bemail.core.model.Attachment

/** A mail body made safe to show: a whole document, and whether pictures from the network were left out. */
data class RenderedMail(val document: String, val blockedRemote: Boolean)

/** Sanitises the HTML of a message. [allowRemote] keeps pictures that are loaded from the network. */
fun interface HtmlRenderer {
    fun render(html: String, allowRemote: Boolean): RenderedMail
}

/** Gets attachments out of the app. Both throw [com.bemail.core.model.MailFailure]. */
interface AttachmentHandler {
    /** Opens the file in another app. */
    suspend fun open(messageId: String, attachment: Attachment)

    /** Writes it to the document the user picked. */
    suspend fun save(messageId: String, attachment: Attachment, destination: String)
}
