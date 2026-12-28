package com.bemail.core.ui

import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.component.UiMessage
import com.bemail.core.model.FolderRole

/** Archive or delete, with an Undo snackbar that outlives the screen. */
fun MailRepository.moveWithUndo(messenger: Messenger, id: String, role: FolderRole) {
    val undo = move(id, role) ?: return
    val text = if (role == FolderRole.TRASH) "Deleted" else "Archived"
    messenger.show(UiMessage(text, "Undo", millis = 6_000) { undo(undo) })
}
