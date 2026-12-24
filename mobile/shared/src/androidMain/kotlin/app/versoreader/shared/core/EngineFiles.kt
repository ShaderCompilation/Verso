package app.versoreader.shared.core

import android.content.res.AssetManager
import java.io.File
import java.io.FileOutputStream
import java.io.IOException

/**
 * Extracts the engine files shipped as APK assets (crengine's CSS and
 * hyphenation patterns and Verso's book fonts) into `<data>/cre` and
 * `<data>/fonts` on first run, whenever the app version changes, and when a
 * required file is missing. The word-form packs extract separately
 * ([extractWordForms]), as nothing needs them to open.
 */
class EngineFiles(
    private val assets: AssetManager,
    private val dataDir: File,
    private val version: String,
) {
    /**
     * Extracts the assets unless this version's marker is already present and
     * the required files exist. Returns whether files were extracted.
     */
    fun extractIfNeeded(): Boolean {
        val marker = File(dataDir, VERSION_FILE)
        val wanted = version.trim()
        val marked = marker.isFile && runCatching { marker.readText().trim() }.getOrNull() == wanted
        // A restored backup can bring the marker without the extracted files.
        if (marked && File(dataDir, "cre/epub.css").isFile &&
            assets.list("engine/fonts")?.all { File(dataDir, "fonts/$it").isFile } == true
        ) {
            return false
        }
        val creDir = File(dataDir, "cre")
        if (creDir.exists() && !creDir.deleteRecursively()) {
            throw IOException("cannot clear $creDir")
        }
        if (!creDir.mkdirs() && !creDir.isDirectory) throw IOException("cannot create $creDir")
        val fontsDir = File(dataDir, "fonts")
        if (!fontsDir.mkdirs() && !fontsDir.isDirectory) throw IOException("cannot create $fontsDir")
        // Font packs are subfolders of fontsDir; only our top-level extracted
        // book fonts are cleared.
        fontsDir.listFiles()?.filter { it.isFile }?.forEach { file ->
            if (!file.delete()) throw IOException("cannot remove $file")
        }
        copyTree("engine/cre", creDir)
        copyTree("engine/fonts", fontsDir)
        if (!dataDir.mkdirs() && !dataDir.isDirectory) throw IOException("cannot create $dataDir")
        val temp = File(dataDir, "$VERSION_FILE.tmp")
        temp.writeText("$wanted\n")
        if (!temp.renameTo(marker)) {
            temp.delete()
            throw IOException("cannot write $marker")
        }
        return true
    }

    /**
     * Puts the bundled word-form packs in `<data>/wordforms`, where the core
     * looks: replaced when the app version changes, restored when missing.
     * Other packs in the folder stay. Returns whether a pack was written.
     * Call it off the UI and bridge threads; a pack appears whole or not at all.
     */
    fun extractWordForms(): Boolean = synchronized(wordFormsLock) {
        val dir = File(dataDir, "wordforms")
        if (!dir.mkdirs() && !dir.isDirectory) throw IOException("cannot create $dir")
        val wanted = version.trim()
        var extracted = false
        for (name in assets.list("engine/wordforms").orEmpty()) {
            val pack = File(dir, name)
            val marker = File(dir, "$name.version")
            if (pack.isFile && marker.isFile && marker.readText().trim() == wanted) continue
            val temp = File(dir, "$name.tmp")
            assets.open("engine/wordforms/$name").use { input ->
                FileOutputStream(temp).use { output ->
                    input.copyTo(output)
                    output.fd.sync()
                }
            }
            if (!temp.renameTo(pack)) {
                temp.delete()
                throw IOException("cannot write $pack")
            }
            marker.writeText("$wanted\n")
            extracted = true
        }
        extracted
    }

    private fun copyTree(assetPath: String, dest: File) {
        val children = assets.list(assetPath)
        if (children.isNullOrEmpty()) {
            try {
                assets.open(assetPath).use { input ->
                    dest.parentFile?.mkdirs()
                    dest.outputStream().use { output -> input.copyTo(output) }
                }
            } catch (e: IOException) {
                throw IOException("copying asset $assetPath to $dest: ${e.message}", e)
            }
            return
        }
        if (!dest.exists() && !dest.mkdirs()) throw IOException("cannot create $dest")
        for (child in children) {
            copyTree("$assetPath/$child", File(dest, child))
        }
    }

    private companion object {
        const val VERSION_FILE = "engine.version"

        /** A reopened core may start extracting while the last one still is. */
        val wordFormsLock = Any()
    }
}
