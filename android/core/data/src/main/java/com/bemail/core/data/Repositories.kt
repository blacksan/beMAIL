package com.bemail.core.data

import com.bemail.core.model.Account
import com.bemail.core.model.Address
import com.bemail.core.model.Draft
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.MessageSummary
import com.bemail.core.model.Settings
import com.bemail.core.model.SyncProgress
import com.bemail.core.model.ThemeMode
import kotlinx.coroutines.flow.Flow

/** How to put a moved or deleted message back. */
data class MoveUndo(val before: MailMessage)

/**
 * The seam between the UI and the mail engine. Stage 1 runs on [DemoMailRepository]; stage 2 implements this over the
 * shared Rust engine (IMAP, POP3, SMTP) through UniFFI.
 */
interface MailRepository {
    fun observeAccounts(): Flow<List<Account>>
    fun observeFolders(): Flow<List<Folder>>

    /** Newest first. */
    fun observeMessages(query: MailboxQuery): Flow<List<MessageSummary>>
    fun observeMessage(id: String): Flow<MailMessage?>

    /** The other messages of the same conversation, newest first. */
    fun observeConversation(messageId: String): Flow<List<MessageSummary>>
    fun observeSyncProgress(): Flow<SyncProgress?>

    /** The known correspondent with this address, if any. */
    fun contact(email: String): Address?

    suspend fun refresh()
    fun setRead(id: String, read: Boolean)
    fun setStarred(id: String, starred: Boolean)

    /** Moves to the account's folder of this role. Deleting from the trash removes the message. */
    fun move(id: String, role: FolderRole): MoveUndo?
    fun moveToFolder(id: String, folderId: String): MoveUndo?
    fun undo(move: MoveUndo)

    /** Queues [draft]; it is delivered after the undo window and then removed from the drafts. */
    suspend fun queueSend(draft: Draft)

    /** True if the send was stopped in time. */
    fun cancelSend(draftId: String): Boolean
}

interface DraftRepository {
    fun observeDrafts(): Flow<List<Draft>>
    suspend fun get(id: String): Draft?
    suspend fun save(draft: Draft)
    suspend fun delete(id: String)
}

interface SettingsRepository {
    val settings: Flow<Settings>
    suspend fun setThemeMode(mode: ThemeMode)
    suspend fun setWallpaperColors(enabled: Boolean)
}
