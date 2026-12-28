package com.bemail.core.data

import com.bemail.core.model.Account
import com.bemail.core.model.AccountKind
import com.bemail.core.model.Address
import com.bemail.core.model.Attachment
import com.bemail.core.model.Draft
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.MessageSummary
import com.bemail.core.model.SyncProgress
import java.time.Clock
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

const val SEND_UNDO_MILLIS = 5_000L

/** In-memory demo mail. Nothing touches a network, and changes last until the process ends. */
class DemoMailRepository(
    private val clock: Clock,
    private val scope: CoroutineScope,
    private val drafts: DraftRepository,
) : MailRepository {
    private val messages = MutableStateFlow(DemoData.messages(clock.instant()).associateBy { it.id })
    private val pending = ConcurrentHashMap<String, Job>()

    override fun observeAccounts(): Flow<List<Account>> = flowOf(DemoData.accounts)

    override fun observeFolders(): Flow<List<Folder>> = flowOf(DemoData.folders)

    override fun observeMessages(query: MailboxQuery): Flow<List<MessageSummary>> = messages.map { all ->
        val inboxes = DemoData.folders.filter { it.role == FolderRole.INBOX }.map { it.id }.toSet()
        all.values.asSequence().map { it.summary }
            .filter {
                when (query) {
                    MailboxQuery.AllInboxes -> it.folderId in inboxes
                    MailboxQuery.Starred -> it.starred && !it.folderId.endsWith("/trash")
                    is MailboxQuery.InFolder -> it.folderId == query.folderId
                }
            }
            .sortedByDescending { it.sentAt }
            .toList()
    }.distinctUntilChanged()

    override fun observeMessage(id: String): Flow<MailMessage?> = messages.map { it[id] }.distinctUntilChanged()

    override fun observeConversation(messageId: String): Flow<List<MessageSummary>> = messages.map { all ->
        val current = all[messageId] ?: return@map emptyList()
        all.values.map { it.summary }
            .filter { it.id != messageId && it.conversationId == current.summary.conversationId }
            .sortedByDescending { it.sentAt }
    }.distinctUntilChanged()

    override fun observeSyncProgress(): Flow<SyncProgress?> = flowOf(SyncProgress(AccountKind.POP3, 118, 340))

    override fun contact(email: String): Address? =
        messages.value.values.firstOrNull { it.summary.from.email.equals(email, ignoreCase = true) }?.summary?.from

    override suspend fun refresh() {
        delay(700)
    }

    override fun setRead(id: String, read: Boolean) = edit(id) { it.copy(unread = !read) }

    override fun setStarred(id: String, starred: Boolean) = edit(id) { it.copy(starred = starred) }

    private fun edit(id: String, change: (MessageSummary) -> MessageSummary) = messages.update { all ->
        val m = all[id] ?: return@update all
        all + (id to m.copy(summary = change(m.summary)))
    }

    override fun move(id: String, role: FolderRole): MoveUndo? {
        val m = messages.value[id] ?: return null
        val target = DemoData.folders.firstOrNull { it.accountId == m.summary.accountId && it.role == role } ?: return null
        if (target.id == m.summary.folderId) {
            if (role != FolderRole.TRASH) return null
            messages.update { it - id }
            return MoveUndo(m)
        }
        return moveToFolder(id, target.id)
    }

    override fun moveToFolder(id: String, folderId: String): MoveUndo? {
        val m = messages.value[id] ?: return null
        if (m.summary.folderId == folderId) return null
        edit(id) { it.copy(folderId = folderId) }
        return MoveUndo(m)
    }

    override fun undo(move: MoveUndo) = messages.update { all ->
        // Only the location comes back; read and star changes made since are kept.
        val current = all[move.before.id]
        val restored = current?.copy(summary = current.summary.copy(folderId = move.before.summary.folderId)) ?: move.before
        all + (move.before.id to restored)
    }

    override suspend fun queueSend(draft: Draft) {
        drafts.save(draft)
        pending.remove(draft.id)?.cancel()
        pending[draft.id] = scope.launch {
            delay(SEND_UNDO_MILLIS)
            // Removing the entry is what makes the send final: cancelSend cannot succeed after this.
            if (pending.remove(draft.id) == null) return@launch
            deliver(draft)
            drafts.delete(draft.id)
        }
    }

    override fun cancelSend(draftId: String): Boolean {
        val job = pending.remove(draftId) ?: return false
        job.cancel()
        return true
    }

    private fun deliver(draft: Draft) {
        val account = DemoData.accounts.first { it.id == draft.accountId }
        val id = "sent-${clock.millis()}-${draft.id}"
        val preview = draft.body.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty()
        val message = MailMessage(
            summary = MessageSummary(
                id = id,
                accountId = account.id,
                folderId = DemoData.folderId(account.id, FolderRole.SENT),
                conversationId = id,
                from = Address("You", account.email),
                subject = draft.subject.ifBlank { "(no subject)" },
                preview = preview,
                sentAt = clock.instant(),
                unread = false,
                starred = false,
                hasAttachments = draft.attachments.isNotEmpty(),
            ),
            to = draft.to.map { Address(it, it) },
            cc = draft.cc.map { Address(it, it) },
            bodyText = draft.body,
            attachments = draft.attachments.map { Attachment(it.uri, it.name, it.sizeBytes, "application/octet-stream") },
        )
        messages.update { it + (id to message) }
    }
}
