package io.github.jlai403.lapcraft.core.native

import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption

internal object NativeBridge {
    private var loaded = false

    @Synchronized
    fun load() {
        if (loaded) return
        try {
            System.loadLibrary(LIBRARY)
            loaded = true
            return
        } catch (error: UnsatisfiedLinkError) {
            if (!error.message.orEmpty().contains("already loaded in another classloader")) {
                throw error
            }
        }
        val source = libraryDirectory()
        val target = Files.createTempDirectory("lapcraft-blood-").toFile()
        target.deleteOnExit()
        for (name in DEPENDENCIES) {
            val from = File(source, System.mapLibraryName(name))
            val to = File(target, System.mapLibraryName(name))
            Files.copy(from.toPath(), to.toPath(), StandardCopyOption.REPLACE_EXISTING)
            to.deleteOnExit()
        }
        System.load(File(target, System.mapLibraryName(LIBRARY)).absolutePath)
        loaded = true
    }

    private fun libraryDirectory(): File {
        val mapped = System.mapLibraryName(LIBRARY)
        val entries = System.getProperty("java.library.path").orEmpty().split(File.pathSeparator)
        for (entry in entries) {
            val directory = File(entry)
            if (File(directory, mapped).isFile) return directory
        }
        error("cannot locate $mapped in java.library.path")
    }

    private const val LIBRARY = "lapcraft_blood_jni"
    private val DEPENDENCIES = listOf("lapcraft_blood_jni", "lapcraft_blood", "lapcraft_hud")
}
