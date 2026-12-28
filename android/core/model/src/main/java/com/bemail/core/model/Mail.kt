package com.bemail.core.model

import java.time.Instant

@kotlinx.serialization.Serializable
enum class AccountKind(val label: String) { GMAIL("Gmail"), OUTLOOK("Outlook"), IMAP("IMAP"), POP3("POP3") }

data class Account(val id: String, val name: String, val email: String, val kind: AccountKind)

enum class FolderRole { INBOX, SENT, ARCHIVE, SPAM, TRASH, CUSTOM }

data class Folder(val id: String, val accountId: String, val name: String, val role: FolderRole)

/** A correspondent. [color] is the ARGB background of their initials avatar. */
data class Address(val name: String, val email: String, val color: Long = avatarColorFor(email)) {
    val initials: String
        get() = name.ifBlank { email }.split(' ', '.', '@').filter { it.isNotBlank() }.take(2)
            .joinToString("") { it.first().uppercase() }
}

private val AvatarColors = longArrayOf(
    0xFF5B3FA8, 0xFF14606B, 0xFF8A2D3B, 0xFF3E5A2A, 0xFF2B3A67, 0xFF4A2E1F, 0xFF5C2450, 0xFF1F3B57,
)

fun avatarColorFor(email: String): Long = AvatarColors[Math.floorMod(email.lowercase().hashCode(), AvatarColors.size)]

data class Attachment(val id: String, val name: String, val sizeBytes: Long, val mimeType: String) {
    val isImage: Boolean get() = mimeType.startsWith("image/")
}

/** What a list row needs. */
data class MessageSummary(
    val id: String,
    val accountId: String,
    val folderId: String,
    val conversationId: String,
    val from: Address,
    val subject: String,
    val preview: String,
    val sentAt: Instant,
    val unread: Boolean,
    val starred: Boolean,
    val hasAttachments: Boolean,
)

data class MailMessage(
    val summary: MessageSummary,
    val to: List<Address>,
    val cc: List<Address> = emptyList(),
    val bodyText: String,
    val bodyHtml: String? = null,
    val attachments: List<Attachment> = emptyList(),
) {
    val id: String get() = summary.id
}

/** Progress of a mailbox download. */
data class SyncProgress(val protocol: AccountKind, val done: Int, val total: Int)

sealed interface MailboxQuery {
    data object AllInboxes : MailboxQuery
    data object Starred : MailboxQuery
    data class InFolder(val folderId: String) : MailboxQuery
}
