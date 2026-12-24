package app.versoreader.shared.core

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.TransactionTooLargeException
import androidx.core.content.FileProvider
import java.io.File

/** [Sharing] over Android's clipboard and share sheet; uses the application context. */
class AndroidSharing(context: Context) : Sharing {
    private val appContext = context.applicationContext

    override fun copyText(text: String): Boolean = try {
        val clipboard = appContext.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        clipboard.setPrimaryClip(ClipData.newPlainText(null, text))
        true
    } catch (e: TransactionTooLargeException) {
        VersoLog.w("Sharing", "the clipboard refused ${text.length} characters: $e")
        false
    } catch (e: RuntimeException) {
        VersoLog.w("Sharing", "copying text failed: $e")
        false
    }

    override fun shareText(text: String): Boolean = try {
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, text)
        }
        appContext.startActivity(
            Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
        true
    } catch (e: TransactionTooLargeException) {
        VersoLog.w("Sharing", "sharing ${text.length} characters failed: $e")
        false
    } catch (e: RuntimeException) {
        VersoLog.w("Sharing", "sharing text failed: $e")
        false
    }

    override fun shareTextFile(name: String, text: String): Boolean {
        // An Intent's extras go through Binder, which refuses text this
        // large; a cache file travels as a content URI instead.
        val file = try {
            val dir = File(appContext.cacheDir, "share").apply { mkdirs() }
            File(dir, safeName(name)).apply { writeText(text) }
        } catch (e: Exception) {
            VersoLog.w("Sharing", "writing the file to share failed: $e")
            return false
        }
        return shareFile(file.path)
    }

    override fun shareFile(path: String): Boolean {
        val file = File(path)
        val uri = try {
            FileProvider.getUriForFile(appContext, "${appContext.packageName}.fileprovider", file)
        } catch (e: RuntimeException) {
            VersoLog.w("Sharing", "no shareable URI for $path: $e")
            return false
        }
        return try {
            val send = Intent(Intent.ACTION_SEND).apply {
                type = mimeTypeOf(file.name)
                putExtra(Intent.EXTRA_STREAM, uri)
                clipData = ClipData.newUri(appContext.contentResolver, null, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            appContext.startActivity(
                Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            true
        } catch (e: TransactionTooLargeException) {
            VersoLog.w("Sharing", "sharing ${file.name} failed: $e")
            false
        } catch (e: RuntimeException) {
            VersoLog.w("Sharing", "sharing ${file.name} failed: $e")
            false
        }
    }

    /** A name without a directory, and never empty, for a cache file. */
    private fun safeName(name: String): String =
        File(name).name.takeIf { it.isNotEmpty() && it != "." && it != ".." } ?: "export.txt"

    private fun mimeTypeOf(name: String): String =
        if (name.endsWith(".txt")) "text/plain" else "text/markdown"
}