package com.bemail.core.engine

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import com.bemail.core.data.AttachmentStaging
import com.bemail.core.model.DraftAttachment
import com.bemail.core.model.FailureKind
import com.bemail.core.model.MailFailure
import com.bemail.core.model.safeFileName
import java.io.File
import java.io.InputStream
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Larger files are refused by most mail servers, and the engine builds a message in memory. */
const val MAX_ATTACHMENT_BYTES = 30L * 1024 * 1024

/**
 * Whether content another app offers may be attached. Only `content:` URIs of other apps: a `file:` path, or our own
 * provider, could name a private file of this app.
 */
fun mayAttach(scheme: String?, authority: String?, packageName: String): Boolean =
    scheme == ContentResolver.SCHEME_CONTENT && authority != null &&
        authority.substringAfterLast('@').let { it != packageName && !it.startsWith("$packageName.") }

class FileStaging(context: Context) : AttachmentStaging {
    private val context = context.applicationContext
    private val dir = File(this.context.noBackupFilesDir, "outgoing")

    override fun newFile(name: String): File {
        val folder = File(dir, UUID.randomUUID().toString())
        if (!folder.mkdirs()) throw MailFailure(FailureKind.STORAGE, "Could not make room for the attachment")
        return File(folder, safeFileName(name))
    }

    override suspend fun stage(uri: String): DraftAttachment = withContext(Dispatchers.IO) {
        val parsed = Uri.parse(uri)
        if (!mayAttach(parsed.scheme, parsed.authority, context.packageName)) {
            throw MailFailure(FailureKind.INPUT, "That file cannot be attached")
        }
        var name = parsed.lastPathSegment ?: "attachment"
        try {
            context.contentResolver.query(parsed, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0)?.let { name = it }
            }
            val input = context.contentResolver.openInputStream(parsed)
                ?: throw MailFailure(FailureKind.INPUT, "That file cannot be opened")
            val file = newFile(name)
            val size = input.use { copy(it, file) }
            DraftAttachment(file.name, size, file.absolutePath)
        } catch (e: MailFailure) {
            throw e
        } catch (e: Exception) {
            throw MailFailure(FailureKind.INPUT, "That file cannot be read")
        }
    }

    private fun copy(input: InputStream, to: File): Long {
        var total = 0L
        to.outputStream().use { out ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                total += read
                if (total > MAX_ATTACHMENT_BYTES) {
                    out.close()
                    to.delete()
                    throw MailFailure(FailureKind.INPUT, "Attachments can be up to 30 MB")
                }
                out.write(buffer, 0, read)
            }
        }
        return total
    }

    override suspend fun clean(keep: Set<String>) = withContext(Dispatchers.IO) {
        // Recent ones may belong to a draft that is being written right now.
        val old = System.currentTimeMillis() - 24 * 60 * 60 * 1000
        dir.listFiles().orEmpty().filter { folder -> folder.lastModified() < old && folder.listFiles().orEmpty().none { it.absolutePath in keep } }
            .forEach { it.deleteRecursively() }
    }
}
