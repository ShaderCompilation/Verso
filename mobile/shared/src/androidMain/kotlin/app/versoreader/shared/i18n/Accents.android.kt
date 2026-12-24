package app.versoreader.shared.i18n

import java.text.Normalizer

private val marks = Regex("\\p{M}+")

internal actual fun stripAccents(text: String): String =
    Normalizer.normalize(Normalizer.normalize(text, Normalizer.Form.NFD).replace(marks, ""), Normalizer.Form.NFC)
