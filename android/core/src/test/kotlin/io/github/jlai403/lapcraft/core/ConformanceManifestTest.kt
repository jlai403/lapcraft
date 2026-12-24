package io.github.jlai403.lapcraft.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.security.MessageDigest

class ConformanceManifestTest {
    @Test
    fun `every listed fixture exists and matches its recorded hash`() {
        val manifestText = resourceText("/manifest.json")
        val manifest = Json.parseToJsonElement(manifestText).jsonObject
        assertEquals(1, manifest.getValue("schema_version").jsonPrimitive.content.toInt())

        val fixtures = manifest.getValue("fixtures").jsonArray
        assertTrue(fixtures.isNotEmpty(), "manifest should list at least one fixture")
        val ids = mutableSetOf<String>()
        fixtures.forEach { element ->
            val fixture = element.jsonObject
            val id = fixture.getValue("id").jsonPrimitive.content
            val path = fixture.getValue("path").jsonPrimitive.content
            val sha256 = fixture.getValue("sha256").jsonPrimitive.content
            assertTrue(ids.add(id), "duplicate fixture id $id")
            assertTrue(
                sha256.matches(Regex("[0-9a-f]{64}")),
                "fixture $id has non-canonical sha256 $sha256",
            )
            val resource = javaClass.getResourceAsStream("/$path")
            assertNotNull(resource, "missing fixture resource /$path")
            val bytes = resource!!.use { it.readBytes() }
            assertEquals(sha256, sha256Hex(bytes), "fixture $id hash mismatch")
        }
    }

    private fun resourceText(path: String): String {
        val stream = javaClass.getResourceAsStream(path)
        assertNotNull(stream, "missing resource $path")
        return stream!!.use { it.readBytes().decodeToString() }
    }

    private fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        return buildString(digest.size * 2) {
            digest.forEach { byte ->
                val value = byte.toInt() and 0xFF
                append(value.toString(16).padStart(2, '0'))
            }
        }
    }
}
