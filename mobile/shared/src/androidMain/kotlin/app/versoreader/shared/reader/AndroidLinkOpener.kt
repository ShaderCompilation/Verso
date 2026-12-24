package app.versoreader.shared.reader

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import app.versoreader.shared.core.VersoLog

/** [LinkOpener] over Android's browser and mail apps; never throws when none answers. */
class AndroidLinkOpener(context: Context) : LinkOpener {
    private val appContext = context.applicationContext

    override fun open(url: String): Boolean = try {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        appContext.startActivity(intent)
        true
    } catch (e: ActivityNotFoundException) {
        VersoLog.i("Reader", "no app opens a link: ${e.message}")
        false
    } catch (e: Exception) {
        VersoLog.e("Reader", "opening a link failed: $e")
        false
    }
}
