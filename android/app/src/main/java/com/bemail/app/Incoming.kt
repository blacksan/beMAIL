package com.bemail.app

import android.content.Intent
import android.net.Uri
import androidx.core.content.IntentCompat
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.ComposeRequest
import com.bemail.core.model.Draft
import com.bemail.core.model.MailFailure
import com.bemail.core.model.parseMailto
import kotlinx.coroutines.flow.first

/** What another app asked us to write, or null if the intent is not about writing mail. */
internal fun composeRequest(intent: Intent): ComposeRequest? = when (intent.action) {
    Intent.ACTION_VIEW, Intent.ACTION_SENDTO -> intent.data?.takeIf { it.scheme.equals("mailto", ignoreCase = true) }
        ?.let { parseMailto(it.toString()) }
    Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE -> {
        fun list(extra: String) = intent.getStringArrayExtra(extra)?.toList().orEmpty()
        val uris = if (intent.action == Intent.ACTION_SEND) {
            listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
        } else {
            IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
        }
        ComposeRequest(
            to = list(Intent.EXTRA_EMAIL),
            cc = list(Intent.EXTRA_CC),
            bcc = list(Intent.EXTRA_BCC),
            subject = intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)?.toString().orEmpty(),
            body = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString().orEmpty(),
            attachments = uris.map { it.toString() },
        )
    }
    else -> null
}

/** Turns [request] into a saved draft and opens it. Nothing is sent without the user pressing Send. */
internal suspend fun draftFrom(container: AppContainer, request: ComposeRequest) {
    val env = if (container.settings.settings.first().demo) container.demo else container.real
    try {
        val account = env.mail.observeAccounts().first().firstOrNull()
        if (account == null) {
            container.messenger.show("Add an account first, then share again")
            return
        }
        var problem: String? = null
        val attachments = request.attachments.mapNotNull {
            try {
                env.staging.stage(it)
            } catch (e: MailFailure) {
                problem = e.message
                null
            }
        }
        val draft = Draft(
            id = "shared-${env.clock.millis()}",
            accountId = account.id,
            to = request.to,
            cc = request.cc,
            bcc = request.bcc,
            subject = request.subject,
            body = request.body,
            attachments = attachments,
        )
        env.drafts.save(draft)
        problem?.let(container.messenger::show)
        container.requests.send(ComposeKey(ComposeMode.NEW, draftId = draft.id))
    } catch (e: MailFailure) {
        container.messenger.show(e.message)
    }
}
