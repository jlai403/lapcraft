package io.github.jlai403.lapcraft.core.hud

class HudGlyphs private constructor(internal val handle: Long) : AutoCloseable {
    val cellWidth: Int
        get() = BloodHud.call { BloodHud.nativeCellWidth(handle) }

    val cellHeight: Int
        get() = BloodHud.call { BloodHud.nativeCellHeight(handle) }

    val classCount: Int
        get() = BloodHud.call { BloodHud.nativeClassCount(handle) }.toInt()

    fun indexOf(char: Char): Int =
        BloodHud.call { BloodHud.nativeIndexOf(handle, char) }

    override fun close() {
        if (handle != 0L && !closed) {
            closed = true
            BloodHud.call { BloodHud.nativeFree(handle) }
        }
    }

    private var closed = false

    companion object {
        const val MAGIC = "HUD2"
        const val PIPELINE_VERSION = 2

        fun fromBinary(bytes: ByteArray): HudGlyphs {
            val handle = BloodHud.call { BloodHud.nativeNew(bytes) }
            require(handle != 0L) {
                "invalid HUD atlas: expected $MAGIC pipeline $PIPELINE_VERSION"
            }
            return HudGlyphs(handle)
        }
    }
}
