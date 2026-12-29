package dev.proximity.phone.service

/** Section 8: retry after 5, 15, 30 and then every 60 seconds. */
class RetrySchedule {
    private var attempts = 0

    fun nextDelayMillis(): Long = DELAYS_SECONDS[minOf(attempts++, DELAYS_SECONDS.lastIndex)] * 1000L

    fun reset() {
        attempts = 0
    }

    private companion object {
        val DELAYS_SECONDS = intArrayOf(5, 15, 30, 60)
    }
}
