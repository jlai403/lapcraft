package io.github.jlai403.lapcraft.app.service

/**
 * What the demo capture script is doing, as written to a global setting by
 * `tools/demo/capture.sh`.
 *
 * The value is `waiting:<seconds>`, `running`, `failed` or `off`. Waiting carries the
 * remaining budget so the notification can count down and the user knows when the
 * script will give up.
 */
data class CapturePhase(val kind: Kind, val budgetSeconds: Int = 0) {
    enum class Kind { Waiting, Running, Failed }

    companion object {
        const val KEY = "lapcraft_capture_phase"

        fun parse(raw: String?): CapturePhase? {
            val value = raw.orEmpty().trim()
            if (value.isEmpty() || value == "off") return null
            val name = value.substringBefore(':')
            val kind = when (name) {
                "waiting" -> Kind.Waiting
                "running" -> Kind.Running
                "failed" -> Kind.Failed
                else -> return null
            }
            val seconds = value.substringAfter(':', "").toIntOrNull() ?: 0
            return CapturePhase(kind, seconds.coerceAtLeast(0))
        }
    }
}
