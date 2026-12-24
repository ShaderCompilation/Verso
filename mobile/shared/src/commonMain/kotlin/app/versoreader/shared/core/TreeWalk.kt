package app.versoreader.shared.core

import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull

/** What the app that provides a chosen folder answers. */
interface LinkedTree {
    /** The chosen folder's own document ID. */
    fun root(folder: LinkedFolder): String

    /**
     * What is directly in the folder [id]. Cancelling returns at once, also when the provider
     * never answers. Throws a [TreeException] when it fails.
     */
    suspend fun children(folder: LinkedFolder, id: String): TreeListing
}

class TreeException(val problem: LinkedProblem, cause: Throwable? = null) : Exception(problem.name, cause)

data class TreeListing(
    val entries: List<TreeEntry>,
    /** Set when the provider says there is, or may be, more. */
    val problem: LinkedProblem? = null,
)

data class TreeEntry(
    val id: String,
    val name: String,
    val folder: Boolean,
    val mimeType: String? = null,
    val size: Long? = null,
    val modifiedMs: Long? = null,
)

/** A file in a chosen folder. Unknown sizes and dates are null. */
data class LinkedDocument(
    val id: String,
    val folders: List<String>,
    val name: String,
    val size: Long?,
    val modifiedMs: Long?,
    val mimeType: String?,
)

/** Every file a walk saw, each once. It is the whole folder only without a [problem]. */
internal data class Walked(
    val documents: List<LinkedDocument>,
    val problem: LinkedProblem?,
    val directories: List<List<String>> = emptyList(),
)

/**
 * Walks one chosen folder. Folders are asked for [CALLS] at a time but taken in order, so a file
 * the provider shows in two places is always found in the same one.
 */
internal class TreeWalk(private val tree: LinkedTree, private val folder: LinkedFolder) {
    private class Place(val id: String, val folders: List<String>)

    private class Answer(val listing: TreeListing?, val problem: LinkedProblem?)

    private val seen = HashSet<String>()
    private val documents = ArrayList<LinkedDocument>()
    private var problem: LinkedProblem? = null

    /** Calls [onFiles] with each folder's files as they arrive. */
    suspend fun run(onFiles: (List<LinkedDocument>) -> Unit): Walked = coroutineScope {
        val root = try {
            tree.root(folder)
        } catch (_: Exception) {
            return@coroutineScope Walked(emptyList(), LinkedProblem.Unavailable)
        }
        seen += root
        val directories = ArrayList<List<String>>()
        val waiting = ArrayDeque(listOf(Place(root, emptyList())))
        val asked = ArrayDeque<Pair<Place, Deferred<Answer>>>()
        while (true) {
            while (asked.size < CALLS && waiting.isNotEmpty()) {
                val place = waiting.removeFirst()
                asked += place to async { ask(place.id) }
            }
            val (place, pending) = asked.removeFirstOrNull() ?: break
            val answer = pending.await()
            if (answer.problem == LinkedProblem.TimedOut || (answer.listing == null && place.id == root)) {
                problem = answer.problem
                break
            }
            val listing = answer.listing
            if (listing == null) {
                note(LinkedProblem.Partial)
                continue
            }
            listing.problem?.let(::note)
            directories += place.folders
            take(listing, place, waiting, onFiles)
        }
        coroutineContext.cancelChildren()
        Walked(documents, problem, directories)
    }

    private fun take(
        listing: TreeListing,
        place: Place,
        waiting: ArrayDeque<Place>,
        onFiles: (List<LinkedDocument>) -> Unit,
    ) {
        val files = ArrayList<LinkedDocument>()
        for (entry in listing.entries.sortedBy { it.id }) {
            // Not marked as seen: a visible folder may hold it too.
            if (entry.folder && isSkipped(entry.name)) continue
            if (!seen.add(entry.id)) continue
            if (!entry.folder) {
                files += LinkedDocument(
                    id = entry.id,
                    folders = place.folders,
                    name = entry.name,
                    size = entry.size?.takeIf { it >= 0 },
                    modifiedMs = entry.modifiedMs?.takeIf { it > 0 },
                    mimeType = entry.mimeType,
                )
            } else if (place.folders.size < MAX_DEPTH) {
                waiting += Place(entry.id, place.folders + entry.name)
            } else {
                note(LinkedProblem.Partial)
            }
        }
        if (files.isEmpty()) return
        documents += files
        onFiles(files)
    }

    private suspend fun ask(id: String): Answer = try {
        withTimeoutOrNull(ANSWER_MS) { Answer(tree.children(folder, id), null) } ?: Answer(null, LinkedProblem.TimedOut)
    } catch (e: TreeException) {
        Answer(null, e.problem)
    }

    private fun note(found: LinkedProblem) {
        if (problem == null) problem = found
    }

    private fun isSkipped(name: String) =
        name.isBlank() || name.startsWith('.') || name.endsWith(".sdr", ignoreCase = true) ||
            name.any { it == '/' || it == '\\' || it.isISOControl() }

    companion object {
        const val CALLS = 2

        /** Deeper than any real folder: a provider that invents a new ID at every level would never end. */
        const val MAX_DEPTH = 64

        /** Android's storage asks about every file of a folder before it answers, a few ms each. */
        const val ANSWER_MS = 120_000L
    }
}
