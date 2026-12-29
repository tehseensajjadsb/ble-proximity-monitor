package dev.proximity.phone.service

/** Section 8: retry after 5, 15, 30 and then every 60 seconds. */
class RetrySchedule(private val now: () -> Long) {
    private var attempts = 0
    private var onAirSince: Long? = null

    fun nextDelayMillis(): Long = DELAYS_SECONDS[minOf(attempts++, DELAYS_SECONDS.lastIndex)] * 1000L

    /** Call when an advertisement starts. */
    fun started() {
        if (onAirSince == null) onAirSince = now()
    }

    /**
     * True once an advertisement has lasted long enough, since it last failed, to call the fault
     * over. One that starts and is turned off at once must not restart the delays.
     */
    fun hasRecovered(): Boolean = onAirSince?.let { now() - it >= STABLE_MILLIS } == true

    /** Call on a failure, after [hasRecovered]. */
    fun failed() {
        onAirSince = null
    }

    fun reset() {
        attempts = 0
        onAirSince = null
    }

    companion object {
        const val STABLE_MILLIS = 60_000L
        private val DELAYS_SECONDS = intArrayOf(5, 15, 30, 60)
    }
}
