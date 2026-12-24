package app.versoreader.shared.core

/** Copies and shares plain text and files through the platform. */
interface Sharing {
    /** Copies [text]; false when the platform refused it (for example, too large for the clipboard). */
    fun copyText(text: String): Boolean

    /** Shares [text] through the share sheet; false when the platform refused it. */
    fun shareText(text: String): Boolean

    /**
     * Shares [text] as a file named [name], written to the app's cache first;
     * false when it failed. For text too large for an Intent's extras.
     */
    fun shareTextFile(name: String, text: String): Boolean

    /** Shares the file at [path] as a readable attachment with the receiver only; false when it failed. */
    fun shareFile(path: String): Boolean
}