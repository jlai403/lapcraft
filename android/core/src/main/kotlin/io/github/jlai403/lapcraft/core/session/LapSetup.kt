package io.github.jlai403.lapcraft.core.session

/** GT7 telemetry carries only a TCS-active flag, so TCS level and brake balance are driver-entered. */
val TCS_LEVELS = 0..5
val BRAKE_BALANCE_LEVELS = -5..5

fun tcsLabel(tcs: Int?): String? = when {
    tcs == null -> null
    tcs <= 0 -> "TCS off"
    else -> "TCS $tcs"
}

fun brakeBalanceLabel(balance: Int?): String? =
    balance?.let { if (it > 0) "BB +$it" else "BB $it" }

fun setupLabel(tcs: Int?, brakeBalance: Int?): String? =
    listOfNotNull(tcsLabel(tcs), brakeBalanceLabel(brakeBalance))
        .takeIf { it.isNotEmpty() }
        ?.joinToString(" · ")
