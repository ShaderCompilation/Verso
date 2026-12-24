package app.versoreader

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element

/**
 * Backups and phone-to-phone transfers take only `files/verso/`, so the secrets file, in Android's
 * no-backup folder, is in neither; nor are the copies of a damaged or half-written settings file,
 * which may hold a login from before the secrets had their own file. The word forms come with the
 * app, so they are left out too.
 */
class BackupRulesTest {
    @Test
    fun backupsAndTransfersLeaveSecretsOut() {
        val sections = rules("backup_rules.xml", "full-backup-content") +
            rules("data_extraction_rules.xml", "cloud-backup") +
            rules("data_extraction_rules.xml", "device-transfer")
        assertEquals(3, sections.size)
        for (section in sections) {
            assertEquals(listOf("file:verso/"), section.paths("include"))
            assertTrue(
                section.paths("exclude")
                    .containsAll(listOf("file:verso/settings.json.bad", "file:verso/settings.json.tmp", "file:verso/wordforms/")),
            )
        }
    }

    private fun rules(file: String, tag: String): List<Element> =
        DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(File("src/main/res/xml/$file"))
            .getElementsByTagName(tag).let { nodes -> List(nodes.length) { nodes.item(it) as Element } }

    private fun Element.paths(tag: String): List<String> = getElementsByTagName(tag).let { nodes ->
        List(nodes.length) { nodes.item(it) as Element }
            .map { "${it.getAttribute("domain")}:${it.getAttribute("path")}" }
    }
}
