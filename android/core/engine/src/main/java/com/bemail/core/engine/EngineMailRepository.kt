package com.bemail.core.engine

import com.bemail.core.data.AccountManager
import com.bemail.core.data.MailRepository
import com.bemail.core.data.MoveUndo
import com.bemail.core.data.Queued
import com.bemail.core.data.SEND_UNDO_MILLIS
import com.bemail.core.data.SendTicket
import com.bemail.core.engine.ffi.AccountState
import com.bemail.core.engine.ffi.AddProgress
import com.bemail.core.engine.ffi.AddStep
import com.bemail.core.engine.ffi.MailCoreInterface
import com.bemail.core.engine.ffi.Query
import com.bemail.core.engine.ffi.Scope
import com.bemail.core.model.Account
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.AddStage
import com.bemail.core.model.Address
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
import java.time.Instant
import java.util.Collections
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/** How long a refresh the user is watching may take. */
private const val REFRESH_TIMEOUT_MS = 5_000L

/** Suggestions to ask for: more than are shown, as those already added are left out. */
private const val SUGGESTIONS = 50u

internal fun outboxQuery() = Query(Scope.Outbox, null, false, "", false)

/** The ids of a list, as the strings the screens use, without making them all up front. */
private class Ids(private val ids: List<Long>) : AbstractList<String>() {
    override val size get() = ids.size
    override fun get(index: Int) = ids[index].toString()
}

private fun id(text: String): Long = text.toLongOrNull() ?: throw MailFailure(FailureKind.GONE, "That item no longer exists")

private fun MailQuery.toFfi(): Query {
    val scope = when (val box = box) {
        MailboxQuery.AllInboxes -> Scope.AllInboxes
        MailboxQuery.Starred -> Scope.Starred
        MailboxQuery.Outbox -> Scope.Outbox
        is MailboxQuery.InFolder -> Scope.Folder(id(box.folderId))
    }
    return Query(scope, accountId?.toLong(), unreadOnly, search, false)
}

/** Real mail, through the engine. */
class EngineMailRepository(private val engine: MailEngine, private val drafts: EngineDraftRepository) : MailRepository {
    /** People seen in rows and messages, for their names in recipient chips. */
    private val people: MutableMap<String, Address> = Collections.synchronizedMap(
        object : LinkedHashMap<String, Address>(64, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Address>?) = size > 500
        },
    )

    private fun remember(address: Address) {
        if (address.name != address.email) people[address.email.lowercase()] = address
    }

    override fun observeAccounts(): Flow<List<Account>> = engine.watch { accounts().map { it.toModel() } }.distinctUntilChanged()

    override fun observeFolders(): Flow<List<Folder>> = engine.watch { folders().map { it.toModel() } }.distinctUntilChanged()

    override fun observeList(query: MailQuery, todayFrom: Instant): Flow<MailList> = engine.watch { revision ->
        val found = list(query.toFfi(), todayFrom.epochSecond)
        MailList(Ids(found.ids), found.today.toInt(), revision)
    }

    override suspend fun rows(ids: List<String>): List<MessageSummary> {
        val rows = engine.call { rows(ids.mapNotNull { it.toLongOrNull() }) }.map { it.toModel() }
        rows.forEach { remember(it.from) }
        return rows
    }

    override fun observeChanges(): Flow<Unit> = engine.watch { it }.map { }

    private suspend fun <T : Any> orNull(work: MailCoreInterface.() -> T): T? = try {
        engine.call(work)
    } catch (e: MailFailure) {
        if (e.kind == FailureKind.GONE) null else throw e
    }

    override suspend fun message(id: String): MailMessage? {
        val message = orNull { message(id(id)) }?.toModel() ?: return null
        (message.to + message.cc + message.summary.from).forEach(::remember)
        return message
    }

    override suspend fun folderOf(id: String): String? = orNull { folderOf(id(id)) }?.toString()

    override suspend fun conversation(id: String): List<MessageSummary> =
        orNull { conversation(id(id)) }.orEmpty().map { it.toModel() }

    override fun contact(email: String): Address? = people[email.lowercase()]

    override suspend fun suggest(prefix: String): List<Address> = try {
        val found = engine.call { suggestAddresses(prefix, SUGGESTIONS) }.map { it.toModel() }
        // For the chip of the one that is chosen.
        found.forEach(::remember)
        found
    } catch (e: MailFailure) {
        emptyList()
    }

    override suspend fun searchDirectory(accountId: String, text: String): List<Address> = try {
        val account = accountId.toLongOrNull()
        val found = if (account == null) emptyList() else engine.call { searchDirectory(account, text) }.map { it.toModel() }
        found.forEach(::remember)
        found
    } catch (e: MailFailure) {
        // Offline, or refused: the suggestions from the phone stand on their own.
        emptyList()
    }

    override suspend fun refresh(): String? = try {
        engine.call {
            // Only the message lists: bodies and the outbox carry on by themselves.
            // One that takes longer goes on without a word: its mail appears as it arrives.
            refresh(REFRESH_TIMEOUT_MS.toULong())
            val problems = accounts().mapNotNull { account ->
                when (val state = account.state) {
                    is AccountState.Offline -> "Couldn't reach ${account.settings.name}. Check your connection."
                    is AccountState.Failed -> "${account.settings.name}: ${state.text}"
                    else -> null
                }
            }
            problems.firstOrNull()
        }
    } catch (e: MailFailure) {
        e.message
    }

    override suspend fun setRead(id: String, read: Boolean) = engine.call { setRead(listOf(id(id)), read) }

    override suspend fun setStarred(id: String, starred: Boolean) = engine.call { setStarred(listOf(id(id)), starred) }

    override suspend fun move(id: String, role: FolderRole): MoveUndo? = engine.call {
        val message = id(id)
        val before = folderOf(message)
        moveToRole(listOf(message), role.toFfi())
        if (folderOf(message) == before) null else MoveUndo(id, before.toString())
    }

    override suspend fun moveToFolder(id: String, folderId: String): MoveUndo? = engine.call {
        val message = id(id)
        val before = folderOf(message)
        if (before == id(folderId)) return@call null
        moveTo(listOf(message), id(folderId))
        MoveUndo(id, before.toString())
    }

    override suspend fun undo(move: MoveUndo) = engine.call { moveTo(listOf(id(move.messageId)), id(move.fromFolderId)) }

    override suspend fun deleteForever(id: String) = engine.call { deleteForever(listOf(id(id))) }

    override suspend fun queueSend(draft: Draft): SendTicket {
        val known = drafts.engineId(draft)
        val delay = (SEND_UNDO_MILLIS / 1000).toUInt() + 1u
        val queued = try {
            engine.call { send(draft.toFfi(known), delay) }
        } catch (e: MailFailure) {
            if (e.kind != FailureKind.GONE || known == null) throw e
            engine.call { send(draft.toFfi(null), delay) }
        }
        drafts.queued(draft, queued)
        return SendTicket(queued, "e$queued")
    }

    override suspend fun cancelSend(ticket: SendTicket): Boolean = engine.call { cancelSend(ticket.id) }

    override fun observeOutbox(): Flow<List<Queued>> = engine.watch {
        rows(list(outboxQuery(), 0).ids).mapNotNull { row ->
            val draft = outboxDraft(row.id) ?: return@mapNotNull null
            Queued(SendTicket(draft, "e$draft"), row.toModel(), draftError(draft))
        }
    }.distinctUntilChanged()

    override suspend fun saveAttachment(messageId: String, attachmentId: String, to: File) =
        engine.call {
            // Makes sure the body is here; it may have been listed from headers only.
            message(id(messageId))
            saveAttachment(id(attachmentId), to.absolutePath)
        }
}

/** Accounts, through the engine. [dataDir] is where the engine keeps mail. */
class EngineAccountManager(
    private val engine: MailEngine,
    private val drafts: EngineDraftRepository,
    private val dataDir: File,
    private val checkMinutes: suspend () -> Int,
) : AccountManager {
    override suspend fun discover(email: String): AccountSetup? = engine.call { discover(email.trim()) }?.toSetup()

    override suspend fun add(setup: AccountSetup, password: ByteArray, progress: (AddStage) -> Unit): String = try {
        val settings = setup.toFfi(checkMinutes().takeIf { it > 0 } ?: 60)
        engine.call {
            addAccount(
                settings,
                password,
                object : AddProgress {
                    override fun onStep(step: AddStep) = progress(step.toModel())
                },
            ).toString()
        }
    } finally {
        password.fill(0)
    }

    override suspend fun setup(id: String): AccountSetup? =
        engine.call { accounts() }.firstOrNull { it.id.toString() == id }?.settings?.toSetup()

    override suspend fun update(id: String, setup: AccountSetup, password: ByteArray?) = try {
        val settings = setup.toFfi(checkMinutes().takeIf { it > 0 } ?: 60)
        engine.call { updateAccount(id(id), settings, password) }
    } finally {
        password?.fill(0) ?: Unit
    }

    override suspend fun remove(id: String) {
        engine.call { removeAccount(id(id)) }
        drafts.prune()
    }

    override suspend fun storageBytes(): Long = engine.call { dataDir.walkBottomUp().filter { it.isFile }.sumOf { it.length() } }
}
