package com.bemail.core.engine

import com.bemail.core.data.DraftRepository
import com.bemail.core.engine.ffi.SavedDraft
import com.bemail.core.model.Draft
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import com.bemail.core.model.MailText
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Drafts kept by the engine, which is what sends them. [side] keeps what the engine's plain form does not hold (the
 * formatting ranges, the quote apart from the text, half typed addresses), under the screen's own key for the draft.
 * Whenever the two disagree, the engine's copy wins, so nothing typed is lost.
 */
class EngineDraftRepository(private val engine: MailEngine, private val side: DraftRepository) : DraftRepository {
    private val writing = Mutex()

    override fun observeDrafts(): Flow<List<Draft>> =
        combine(side.observeDrafts(), engine.watch { drafts() }) { mine, theirs -> merge(mine, theirs) }

    private fun merge(mine: List<Draft>, theirs: List<SavedDraft>): List<Draft> {
        val byEngine = mine.filter { it.engineId != null }.associateBy { it.engineId }
        val saved = theirs.map { s ->
            val id = checkNotNull(s.draft.id)
            val own = byEngine[id]
            if (own != null && own.accountId == s.draft.account.toString() && own.subject == s.draft.subject &&
                MailText.plain(own) == s.draft.text
            ) {
                own.copy(error = s.error ?: own.error, maybeSent = s.maybeSent || own.maybeSent)
            } else {
                s.toModel(own?.id ?: "e$id")
            }
        }
        return saved + mine.filter { it.engineId == null }
    }

    override suspend fun get(id: String): Draft? {
        val theirs = engine.call { drafts() }
        return merge(side.observeDrafts().first(), theirs).firstOrNull { it.id == id }
    }

    override suspend fun save(draft: Draft) = writing.withLock {
        // Both copies or neither: a caller that goes away must not leave them out of step.
        withContext(NonCancellable) { saveBoth(draft) }
    }

    private suspend fun saveBoth(draft: Draft) {
        // Kept even if the engine cannot take it, for example because the account is being removed.
        val known = draft.engineId ?: side.get(draft.id)?.engineId
        side.save(draft.copy(engineId = known))
        val id = try {
            engine.call { saveDraft(draft.toFfi(known)) }
        } catch (e: MailFailure) {
            if (e.kind != FailureKind.GONE) return
            try {
                engine.call { saveDraft(draft.toFfi(null)) }
            } catch (again: MailFailure) {
                return
            }
        }
        side.save(draft.copy(engineId = id))
    }

    override suspend fun delete(id: String) = writing.withLock {
        val engineId = side.get(id)?.engineId ?: id.removePrefix("e").toLongOrNull().takeIf { id.startsWith("e") }
        if (engineId != null) {
            try {
                engine.call { deleteDraft(engineId) }
            } catch (e: MailFailure) {
                // Being sent right now: it must stay. Anything else is real too.
                if (e.kind != FailureKind.GONE) return@withLock
            }
        }
        side.delete(id)
    }

    /** The engine id a draft was saved under, if any. */
    suspend fun engineId(draft: Draft): Long? = draft.engineId ?: side.get(draft.id)?.engineId

    /** After [draft] was queued: frees its key, and remembers its form in case it comes back. */
    suspend fun queued(draft: Draft, engineId: Long) = writing.withLock {
        side.delete(draft.id)
        side.save(draft.copy(id = "e$engineId", engineId = engineId, error = null, maybeSent = false))
    }

    /** Forgets the records of drafts the engine no longer has: sent, or their account removed. */
    suspend fun prune() = writing.withLock {
        val kept = engine.call {
            val outbox = list(outboxQuery(), 0).ids.mapNotNull { outboxDraft(it) }
            (drafts().mapNotNull { it.draft.id } + outbox).toSet()
        }
        side.observeDrafts().first().filter { it.engineId != null && it.engineId !in kept }.forEach { side.delete(it.id) }
    }
}
