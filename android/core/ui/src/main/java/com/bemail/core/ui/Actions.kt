package com.bemail.core.ui

import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.component.UiMessage
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailFailure
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** Runs [work] in this scope and tells the user if it fails: nothing is said to have worked unless it did. */
fun CoroutineScope.reporting(messenger: Messenger, work: suspend () -> Unit) {
    launch {
        try {
            work()
        } catch (e: MailFailure) {
            messenger.show(e.message)
        }
    }
}

/** Archive, spam or delete, with an Undo snackbar. [scope] must outlive the screen. */
fun MailRepository.moveWithUndo(scope: CoroutineScope, messenger: Messenger, id: String, role: FolderRole) {
    scope.reporting(messenger) {
        val move = move(id, role) ?: return@reporting
        val text = when (role) {
            FolderRole.TRASH -> "Deleted"
            FolderRole.SPAM -> "Marked as spam"
            FolderRole.INBOX -> "Moved to Inbox"
            else -> "Archived"
        }
        messenger.show(UiMessage(text, "Undo", millis = 6_000) { scope.reporting(messenger) { undo(move) } })
    }
}
