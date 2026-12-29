package com.bemail.core.testing

import com.bemail.core.data.DraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.data.MoveUndo
import com.bemail.core.data.Queued
import com.bemail.core.data.SEND_UNDO_MILLIS
import com.bemail.core.data.SendTicket
import com.bemail.core.model.Account
import com.bemail.core.model.AccountStatus
import com.bemail.core.model.Address
import com.bemail.core.model.Attachment
import com.bemail.core.model.Draft
import com.bemail.core.model.FailureKind
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailFailure
import com.bemail.core.model.MailList
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MailQuery
import com.bemail.core.model.MailboxQuery
import com.bemail.core.model.MessageSummary
import java.io.File
import java.time.Clock
import java.time.Instant
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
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

/** In-memory mail for tests. */
class SampleMailRepository(
    private val clock: Clock,
    private val scope: CoroutineScope,
    private val drafts: DraftRepository,
) : MailRepository {
    private val messages = MutableStateFlow(SampleMail.messages(clock.instant()).associateBy { it.id })
    private val pending = ConcurrentHashMap<Long, Pair<String, Job>>()
    private val tickets = AtomicLong()
    private val revisions = AtomicLong()

    override fun observeAccounts(): Flow<List<Account>> = messages.map { all ->
        val inboxes = inboxes()
        SampleMail.accounts.map { account ->
            account.copy(
                unread = all.values.count { it.summary.accountId == account.id && it.summary.unread && it.summary.folderId in inboxes },
                status = AccountStatus.UpToDate(clock.instant()),
            )
        }
    }.distinctUntilChanged()

    override fun observeFolders(): Flow<List<Folder>> = flowOf(SampleMail.folders)

    private fun inboxes() = SampleMail.folders.filter { it.role == FolderRole.INBOX }.map { it.id }.toSet()

    private fun matching(all: Collection<MailMessage>, query: MailQuery): List<MessageSummary> {
        val inboxes = inboxes()
        val needle = query.search.trim()
        return all.asSequence().map { it.summary }
            .filter {
                when (val box = query.box) {
                    MailboxQuery.AllInboxes -> it.folderId in inboxes
                    MailboxQuery.Starred -> it.starred && !it.folderId.endsWith("/trash")
                    MailboxQuery.Outbox -> false
                    is MailboxQuery.InFolder -> it.folderId == box.folderId
                }
            }
            .filter { query.accountId == null || it.accountId == query.accountId }
            .filter { !query.unreadOnly || it.unread }
            .filter { m -> needle.isEmpty() || listOf(m.subject, m.preview, m.from.name, m.from.email).any { it.contains(needle, ignoreCase = true) } }
            .sortedByDescending { it.sentAt }
            .toList()
    }

    override fun observeList(query: MailQuery, todayFrom: Instant): Flow<MailList> = messages.map { all ->
        val found = matching(all.values, query)
        MailList(found.map { it.id }, found.count { it.sentAt >= todayFrom }, revisions.incrementAndGet())
    }

    override suspend fun rows(ids: List<String>): List<MessageSummary> = ids.mapNotNull { messages.value[it]?.summary }

    override fun observeChanges(): Flow<Unit> = messages.map { }

    override suspend fun message(id: String): MailMessage? = messages.value[id]

    override suspend fun folderOf(id: String): String? = messages.value[id]?.summary?.folderId

    override suspend fun conversation(id: String): List<MessageSummary> {
        val current = messages.value[id] ?: return emptyList()
        return messages.value.values.map { it.summary }
            .filter { it.id != id && it.conversationId == current.summary.conversationId }
            .sortedByDescending { it.sentAt }
    }

    override fun contact(email: String): Address? =
        messages.value.values.firstOrNull { it.summary.from.email.equals(email, ignoreCase = true) }?.summary?.from

    override suspend fun suggest(prefix: String): List<Address> {
        val typed = prefix.trim()
        if (typed.isEmpty()) return emptyList()
        val people = messages.value.values.sortedByDescending { it.summary.sentAt }
            .flatMap { listOf(it.summary.from) + it.to + it.cc }
            .filter { it.name != "You" }
            .distinctBy { it.email.lowercase() }
        val byAddress = people.filter { it.email.startsWith(typed, ignoreCase = true) }
        val byName = people.filter { p -> p !in byAddress && p.name.split(' ').any { it.startsWith(typed, ignoreCase = true) } }
        return byAddress + byName
    }

    override suspend fun refresh(): String {
        delay(700)
        return "There is no server to check"
    }

    override suspend fun setRead(id: String, read: Boolean) = edit(id) { it.copy(unread = !read) }

    override suspend fun setStarred(id: String, starred: Boolean) = edit(id) { it.copy(starred = starred) }

    private fun edit(id: String, change: (MessageSummary) -> MessageSummary) = messages.update { all ->
        val m = all[id] ?: return@update all
        all + (id to m.copy(summary = change(m.summary)))
    }

    override suspend fun move(id: String, role: FolderRole): MoveUndo? {
        val m = messages.value[id] ?: return null
        val target = SampleMail.folders.firstOrNull { it.accountId == m.summary.accountId && it.role == role } ?: return null
        return moveToFolder(id, target.id)
    }

    override suspend fun moveToFolder(id: String, folderId: String): MoveUndo? {
        val m = messages.value[id] ?: return null
        if (m.summary.folderId == folderId) return null
        edit(id) { it.copy(folderId = folderId) }
        return MoveUndo(id, m.summary.folderId)
    }

    override suspend fun undo(move: MoveUndo) = edit(move.messageId) { it.copy(folderId = move.fromFolderId) }

    override suspend fun deleteForever(id: String) = messages.update { it - id }

    override suspend fun queueSend(draft: Draft): SendTicket {
        drafts.save(draft)
        val ticket = tickets.incrementAndGet()
        pending[ticket] = draft.id to scope.launch {
            delay(SEND_UNDO_MILLIS)
            // Removing the entry is what makes the send final: cancelSend cannot succeed after this.
            if (pending.remove(ticket) == null) return@launch
            deliver(draft)
            drafts.delete(draft.id)
        }
        return SendTicket(ticket, draft.id)
    }

    override suspend fun cancelSend(ticket: SendTicket): Boolean {
        val job = pending.remove(ticket.id) ?: return false
        job.second.cancel()
        return true
    }

    override fun observeOutbox(): Flow<List<Queued>> = flowOf(emptyList())

    override suspend fun saveAttachment(messageId: String, attachmentId: String, to: File): Unit =
        throw MailFailure(FailureKind.UNSUPPORTED, "There is no file to save")

    private fun deliver(draft: Draft) {
        val account = SampleMail.accounts.first { it.id == draft.accountId }
        val id = "sent-${clock.millis()}-${draft.id}"
        val preview = draft.body.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty()
        val message = MailMessage(
            summary = MessageSummary(
                id = id,
                accountId = account.id,
                folderId = SampleMail.folderId(account.id, FolderRole.SENT),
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
