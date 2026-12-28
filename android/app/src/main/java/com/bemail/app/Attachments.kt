package com.bemail.app

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import com.bemail.core.data.MailRepository
import com.bemail.core.model.Attachment
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import com.bemail.core.model.safeFileName
import com.bemail.feature.message.AttachmentHandler
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Copies of attachments handed to other apps; emptied when the app starts. */
fun openedAttachments(context: Context) = File(context.cacheDir, "open")

class Attachments(private val context: Context, private val repository: MailRepository) : AttachmentHandler {
    private suspend fun fetch(messageId: String, attachment: Attachment): File {
        val folder = File(openedAttachments(context), UUID.randomUUID().toString())
        if (!folder.mkdirs()) throw MailFailure(FailureKind.STORAGE, "There is no room for the attachment")
        val file = File(folder, safeFileName(attachment.name))
        repository.saveAttachment(messageId, attachment.id, file)
        return file
    }

    override suspend fun open(messageId: String, attachment: Attachment) {
        val file = fetch(messageId, attachment)
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
        val view = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, attachment.mimeType.ifBlank { "application/octet-stream" })
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        try {
            context.startActivity(view)
        } catch (e: ActivityNotFoundException) {
            throw MailFailure(FailureKind.UNSUPPORTED, "No app on this phone opens this kind of file. Save it instead.")
        }
    }

    override suspend fun save(messageId: String, attachment: Attachment, destination: String) {
        val file = fetch(messageId, attachment)
        try {
            withContext(Dispatchers.IO) {
                try {
                    val out = context.contentResolver.openOutputStream(Uri.parse(destination), "wt")
                        ?: throw MailFailure(FailureKind.STORAGE, "The file could not be saved")
                    out.use { target -> file.inputStream().use { it.copyTo(target) } }
                } catch (e: MailFailure) {
                    throw e
                } catch (e: Exception) {
                    throw MailFailure(FailureKind.STORAGE, "The file could not be saved")
                }
            }
        } finally {
            file.parentFile?.deleteRecursively()
        }
    }
}
