package io.github.jlai403.lapcraft.core.io

import java.io.File
import java.nio.file.Files
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class AtomicFilesTest {
    @Test
    fun `concurrent writes leave the target file intact`() {
        val root = Files.createTempDirectory("atomic-writes").toFile()
        try {
            val target = File(root, "lap.json")
            val pool = Executors.newFixedThreadPool(4)
            val start = CountDownLatch(1)
            val failures = Collections.synchronizedList(mutableListOf<Throwable>())
            val contents = (0 until 500).map { index ->
                """{"value":$index,"padding":"${"x".repeat(256)}"}"""
            }
            val futures = contents.map { content ->
                pool.submit {
                    start.await()
                    runCatching { AtomicFiles.writeText(target, content) }
                        .onFailure { failures.add(it) }
                }
            }
            start.countDown()
            futures.forEach { it.get(10, TimeUnit.SECONDS) }
            pool.shutdown()

            assertTrue(failures.isEmpty(), "concurrent writes failed: $failures")
            assertTrue(target.isFile)
            assertTrue(contents.contains(target.readText()))
        } finally {
            root.deleteRecursively()
        }
    }
}
