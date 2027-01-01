package io.github.jlai403.lapcraft.core.io

import java.io.File
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption

object AtomicFiles {
    fun writeText(file: File, text: String) = writeBytes(file, text.toByteArray())

    fun writeBytes(file: File, bytes: ByteArray) {
        val target = file.absoluteFile.toPath()
        val parent = target.parent
        Files.createDirectories(parent)
        val temp = Files.createTempFile(parent, "${target.fileName}.", ".tmp")
        try {
            Files.write(temp, bytes)
            try {
                Files.move(temp, target, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
            } catch (_: AtomicMoveNotSupportedException) {
                Files.move(temp, target, StandardCopyOption.REPLACE_EXISTING)
            }
        } finally {
            Files.deleteIfExists(temp)
        }
    }
}
