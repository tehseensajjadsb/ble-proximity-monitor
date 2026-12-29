package dev.proximity.phone

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

/** Section 2: the working names may appear only in branding.xml and documentation. */
class NamingTest {
    private val root = File(System.getProperty("projectDir")!!)

    @Test
    fun workingNamesAppearOnlyInBranding() {
        val branding = root.resolve("app/src/main/res/values/branding.xml")
        val names = Regex("<string name=\"(?:app|counterpart)_name\"[^>]*>([^<]+)<")
            .findAll(branding.readText())
            .map { it.groupValues[1] }
            .toList()
        assertEquals(2, names.size)

        val offenders = root.walkTopDown()
            .onEnter { it.name !in setOf("build", ".gradle", ".kotlin", ".idea") }
            .filter { it.isFile && it != branding && it.extension !in setOf("md", "jar", "apk", "log") }
            .filter { file ->
                val text = file.relativeTo(root).path + "\n" + file.readText()
                names.any { text.contains(it, ignoreCase = true) }
            }
            .map { it.relativeTo(root).path }
            .toList()

        assertEquals(emptyList<String>(), offenders)
    }
}
