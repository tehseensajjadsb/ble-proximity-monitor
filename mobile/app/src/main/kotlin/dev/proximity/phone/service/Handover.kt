package dev.proximity.phone.service

/**
 * Restarts an advertisement without a gap: the replacement starts first, and the old one is
 * stopped only once the replacement is on air. Not thread safe; use from one thread.
 */
class Handover<H : Any>(
    private val radio: Radio<H>,
    private val timer: Timer,
    private val onStarted: () -> Unit,
    private val onFailed: (errorCode: Int) -> Unit,
) {
    interface Radio<H> {
        /**
         * Starts one advertisement. [result] gets null once it is on air, otherwise the error
         * code. It may be called again with [LOST] if the advertisement is later turned off.
         */
        fun start(result: (H, Int?) -> Unit): H

        fun stop(handle: H)
    }

    interface Timer {
        fun schedule(delayMillis: Long, action: Runnable)

        fun cancel(action: Runnable)
    }

    private var active: H? = null
    private var pending: H? = null
    private val timeout = Runnable {
        dropPending()
        onFailed(TIMED_OUT)
    }

    /** True while an advertisement that did start has not been stopped. */
    val isActive: Boolean get() = active != null

    val isStarting: Boolean get() = pending != null

    /** The advertisement on air, unless a replacement for it is on its way. */
    val settled: H? get() = active.takeIf { pending == null }

    /** Throws whatever [Radio.start] throws, leaving any running advertisement alone. */
    fun start() {
        dropPending()
        pending = radio.start(::onResult)
        timer.schedule(START_TIMEOUT_MILLIS, timeout)
    }

    fun stop() {
        dropPending()
        active?.let(radio::stop)
        active = null
    }

    private fun onResult(handle: H, error: Int?) {
        if (handle === active && error != null) return lost(handle)
        if (handle !== pending) return // A late answer to an attempt already given up.
        timer.cancel(timeout)
        pending = null
        val old = active
        if (error == null) {
            active = handle
            old?.let(radio::stop)
            onStarted()
        } else if (error == TOO_MANY_ADVERTISERS && old != null) {
            // No room for two at once, so fall back to stopping the old one first.
            radio.stop(old)
            active = null
            try {
                start()
            } catch (_: RuntimeException) {
                onFailed(error)
            }
        } else {
            onFailed(error)
        }
    }

    private fun lost(handle: H) {
        radio.stop(handle)
        active = null
        // A replacement already on its way will report for itself.
        if (pending == null) onFailed(LOST)
    }

    private fun dropPending() {
        timer.cancel(timeout)
        pending?.let(radio::stop)
        pending = null
    }

    companion object {
        /** AdvertiseCallback.ADVERTISE_FAILED_TOO_MANY_ADVERTISERS. */
        const val TOO_MANY_ADVERTISERS = 2

        /** Not an Android code: no answer arrived at all. */
        const val TIMED_OUT = -1

        /** Not an Android code: Android turned a running advertisement off. */
        const val LOST = -2
        const val START_TIMEOUT_MILLIS = 5_000L
    }
}
