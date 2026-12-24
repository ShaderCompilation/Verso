package app.versoreader.shared.core

import uniffi.verso_mobile.MessagePart

/**
 * [source] with its answers kept, so a page built again asks Rust for nothing. It keeps the
 * [maxEntries] used last, and none whose arguments and answer pass [maxText] characters.
 * [fmt] asks [template] for a message's pieces once and fills them itself, so new arguments
 * ask for nothing either; a refusal (null) is kept too, and [source] formats that message.
 * Use one per language. A lock is never held while [source] or [template] is asked.
 */
internal class CachedStrings(
    private val source: Strings,
    private val maxEntries: Int = 2048,
    private val maxText: Int = 512,
    private val template: (String) -> List<MessagePart>? = { null },
) : Strings {
    private val answers = lastUsed<Key, String>()
    private val templates = lastUsed<String, Template>()

    override val code: String get() = cached(Key.Code, 0) { source.code }
    override val name: String get() = cached(Key.Name, 0) { source.name }

    override fun t(id: String): String = cached(Key.Text(id), id.length) { source.t(id) }

    override fun fmt(id: String, args: Map<String, String>): String {
        templateOf(id)?.let { parts -> fill(parts, args)?.let { return it } }
        // A copy: the caller's map may change later.
        val key = Key.Format(id, args.toMap())
        val length = id.length + args.entries.sumOf { it.key.length + it.value.length }
        return cached(key, length) { source.fmt(id, key.args) }
    }

    override fun count(id: String, count: Long): String =
        cached(Key.Count(id, count), id.length) { source.count(id, count) }

    private fun templateOf(id: String): List<MessagePart>? {
        synchronized(templates) { templates[id] }?.let { return it.parts }
        val asked = Template(template(id))
        synchronized(templates) { templates[id] = asked }
        return asked.parts
    }

    /** Null when an argument is missing: Rust has its own answer for that. */
    private fun fill(parts: List<MessagePart>, args: Map<String, String>): String? {
        val text = StringBuilder()
        for (part in parts) {
            when (part) {
                is MessagePart.Text -> text.append(part.text)
                is MessagePart.Argument -> text.append(args[part.name] ?: return null)
            }
        }
        return text.toString()
    }

    private fun <K, V> lastUsed() = object : LinkedHashMap<K, V>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<K, V>): Boolean = size > maxEntries
    }

    private class Template(val parts: List<MessagePart>?)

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
