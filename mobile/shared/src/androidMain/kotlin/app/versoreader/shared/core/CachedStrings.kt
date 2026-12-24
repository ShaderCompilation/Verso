package app.versoreader.shared.core

/**
 * [source] with its answers kept, so a page built again asks Rust for nothing. It keeps the
 * [maxEntries] used last, and none whose arguments and answer pass [maxText] characters.
 * Use one per language. The lock is never held while [source] is asked.
 */
internal class CachedStrings(
    private val source: Strings,
    private val maxEntries: Int = 2048,
    private val maxText: Int = 512,
) : Strings {
    private val answers = object : LinkedHashMap<Key, String>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Key, String>): Boolean = size > maxEntries
    }

    override val code: String get() = cached(Key.Code, 0) { source.code }
    override val name: String get() = cached(Key.Name, 0) { source.name }

    override fun t(id: String): String = cached(Key.Text(id), id.length) { source.t(id) }

    override fun fmt(id: String, args: Map<String, String>): String {
        // A copy: the caller's map may change later.
        val key = Key.Format(id, args.toMap())
        val length = id.length + args.entries.sumOf { it.key.length + it.value.length }
        return cached(key, length) { source.fmt(id, key.args) }
    }

    override fun count(id: String, count: Long): String =
        cached(Key.Count(id, count), id.length) { source.count(id, count) }

    private inline fun cached(key: Key, keyLength: Int, ask: () -> String): String {
        synchronized(answers) { answers[key] }?.let { return it }
        val answer = ask()
        if (keyLength + answer.length <= maxText) synchronized(answers) { answers[key] = answer }
        return answer
    }

    private sealed interface Key {
        data object Code : Key
        data object Name : Key
        data class Text(val id: String) : Key
        data class Format(val id: String, val args: Map<String, String>) : Key
        data class Count(val id: String, val count: Long) : Key
    }
}
