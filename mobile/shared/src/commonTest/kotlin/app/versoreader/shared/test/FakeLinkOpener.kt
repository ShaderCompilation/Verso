package app.versoreader.shared.test

import app.versoreader.shared.reader.LinkOpener

class FakeLinkOpener(var result: Boolean = true) : LinkOpener {
    val opened = mutableListOf<String>()

    override fun open(url: String): Boolean {
        opened += url
        return result
    }
}
