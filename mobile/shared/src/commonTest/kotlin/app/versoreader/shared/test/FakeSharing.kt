package app.versoreader.shared.test

import app.versoreader.shared.core.Sharing

class FakeSharing : Sharing {
    val copied = mutableListOf<String>()
    val shared = mutableListOf<String>()
    val sharedTextFiles = mutableListOf<Pair<String, String>>()
    val sharedFiles = mutableListOf<String>()

    /** What every call answers; false stands for a platform refusal. */
    var succeeds = true

    override fun copyText(text: String): Boolean {
        copied += text
        return succeeds
    }

    override fun shareText(text: String): Boolean {
        shared += text
        return succeeds
    }

    override fun shareTextFile(name: String, text: String): Boolean {
        sharedTextFiles += name to text
        return succeeds
    }

    override fun shareFile(path: String): Boolean {
        sharedFiles += path
        return succeeds
    }
}