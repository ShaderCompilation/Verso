package app.versoreader.shared.i18n

/** [text] without its combining marks: "é" becomes "e", "ё" becomes "е". */
internal expect fun stripAccents(text: String): String
