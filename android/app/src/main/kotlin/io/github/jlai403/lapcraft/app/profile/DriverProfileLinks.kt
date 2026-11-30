package io.github.jlai403.lapcraft.app.profile

import java.net.URLEncoder
import java.nio.charset.StandardCharsets

object DriverProfileLinks {
    val gridStatsHome: String = "https://gt-gridstats.com"

    val granTurismoHome: String = "https://www.gran-turismo.com"

    fun gridStats(psnId: String): String = "https://gt-gridstats.com/player/${encode(psnId)}"

    private fun encode(value: String): String =
        URLEncoder.encode(value.trim(), StandardCharsets.UTF_8.toString()).replace("+", "%20")
}
