package dev.proximity.phone.service

/**
 * Limits how long the processor is kept awake while starting or retrying. Retry and timeout
 * timers stop while it sleeps, but a fault that never clears must not drain the battery.
 */
class AwakeBudget(private val now: () -> Long) {
    private var since: Long? = null

    /** How long to hold the wake lock for a wait of [waitMillis]. Zero once the budget is spent. */
    fun grant(waitMillis: Long): Long {
        val start = since ?: now().also { since = it }
        return (start + LIMIT_MILLIS - now()).coerceIn(0L, waitMillis + MARGIN_MILLIS)
    }

    /** Call when the attempt has ended, successfully or not to be repeated. */
    fun reset() {
        since = null
    }

    companion object {
        const val LIMIT_MILLIS = 10 * 60_000L
        const val MARGIN_MILLIS = 5_000L
    }
}
