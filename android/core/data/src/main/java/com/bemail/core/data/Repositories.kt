package com.bemail.core.data

import com.bemail.core.model.Account
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.AddStage
import com.bemail.core.model.Address
import com.bemail.core.model.Draft
import com.bemail.core.model.DraftAttachment
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailList
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MailQuery
import com.bemail.core.model.MessageSummary
import com.bemail.core.model.Settings
import com.bemail.core.model.ThemeMode
import java.io.File
import java.time.Instant
import kotlinx.coroutines.flow.Flow

/** How long a sent message waits, so that it can be taken back. */
const val SEND_UNDO_MILLIS = 5_000L

/** How to put a moved message back. */
data class MoveUndo(val messageId: String, val fromFolderId: String)

/** A queued message; [draftId] is the draft it goes back to if the send is stopped. */
data class SendTicket(val id: Long, val draftId: String)

/** A message waiting to leave. */
data class Queued(val ticket: SendTicket, val summary: MessageSummary, val problem: String?)

/**
 * The seam between the UI and the mail.
 * Calls that reach the engine suspend and throw [com.bemail.core.model.MailFailure].
 */
interface MailRepository {
    fun observeAccounts(): Flow<List<Account>>
    fun observeFolders(): Flow<List<Folder>>

    /** Every id of the list, newest first, again whenever something changes. Today starts at [todayFrom]. */
    fun observeList(query: MailQuery, todayFrom: Instant): Flow<MailList>

    /** Rows in the order of [ids]; messages that are gone are left out. */
    suspend fun rows(ids: List<String>): List<MessageSummary>

    /** Emits at once, then whenever mail, folders or accounts change. */
    fun observeChanges(): Flow<Unit>

    /** The whole message, downloading it if needed. Null if it no longer exists. */
    suspend fun message(id: String): MailMessage?

    suspend fun folderOf(id: String): String?

    /** The other messages of the same conversation, newest first. */
    suspend fun conversation(id: String): List<MessageSummary>

    /** The known correspondent with this address, if any. */
    fun contact(email: String): Address?

    /**
     * People in the user's mail whose address, or a word of whose name, starts with [prefix], the likeliest first.
     * Empty if it could not be read. More than are shown, so that some can be left out.
     */
    suspend fun suggest(prefix: String): List<Address>

    /**
     * People the account's own mail server knows: the contacts kept there and the organisation's directory. Asks the
     * server, which takes a moment; empty if it has none or cannot be reached.
     */
    suspend fun searchDirectory(accountId: String, text: String): List<Address> = emptyList()

    /** Checks every account now, until the message lists are up to date. Returns what went wrong, or null. */
    suspend fun refresh(): String?

    suspend fun setRead(id: String, read: Boolean)
    suspend fun setStarred(id: String, starred: Boolean)

    /** Moves to the account's folder of this role; null if it is already there. */
    suspend fun move(id: String, role: FolderRole): MoveUndo?
    suspend fun moveToFolder(id: String, folderId: String): MoveUndo?
    suspend fun undo(move: MoveUndo)

    /** Deletes for good, on the server too. */
    suspend fun deleteForever(id: String)

    /** Queues [draft]; it leaves after the undo window. */
    suspend fun queueSend(draft: Draft): SendTicket

    /** True if the send was stopped in time. */
    suspend fun cancelSend(ticket: SendTicket): Boolean

    fun observeOutbox(): Flow<List<Queued>>

    /** Writes an attachment to [to]. */
    suspend fun saveAttachment(messageId: String, attachmentId: String, to: File)
}

/** Adding, changing and removing real accounts. */
interface AccountManager {
    /** Likely settings for an address, asked of its own domain only. */
    suspend fun discover(email: String): AccountSetup?

    /** Signs in to both servers, then saves. [password] is wiped before returning. */
    suspend fun add(setup: AccountSetup, password: ByteArray, progress: (AddStage) -> Unit): String

    suspend fun setup(id: String): AccountSetup?

    /** [password] of null keeps the stored one. */
    suspend fun update(id: String, setup: AccountSetup, password: ByteArray?)

    /** Removes the account, its password and its mail on this phone. Nothing changes on the server. */
    suspend fun remove(id: String)

    /** Bytes of mail held on this phone. */
    suspend fun storageBytes(): Long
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
    suspend fun setCheckMinutes(minutes: Int)
    suspend fun setAutoUpdate(enabled: Boolean)
    suspend fun setSearchDirectory(enabled: Boolean)
}

/** Files to be attached, copied into the app's own storage so they are still there when the message leaves. */
interface AttachmentStaging {
    /** Copies the content behind a URI another app gave us. Throws [com.bemail.core.model.MailFailure]. */
    suspend fun stage(uri: String): DraftAttachment

    /** A place for a new file of this name. */
    fun newFile(name: String): File

    /** Removes staged files that are not in [keep]. */
    suspend fun clean(keep: Set<String>)
}
