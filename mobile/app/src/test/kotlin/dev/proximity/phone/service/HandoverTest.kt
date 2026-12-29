package dev.proximity.phone.service

import org.junit.Assert.assertEquals
import org.junit.Test

class HandoverTest {
    private class Attempt(val result: (Attempt, Int?) -> Unit)

    private val attempts = mutableListOf<Attempt>()
    private val stopped = mutableListOf<Int>()
    private val outcomes = mutableListOf<String>()
    private var timeout: Runnable? = null

    private val handover = Handover(
        object : Handover.Radio<Attempt> {
            override fun start(result: (Attempt, Int?) -> Unit) = Attempt(result).also(attempts::add)

            override fun stop(handle: Attempt) {
                stopped += attempts.indexOf(handle)
            }
        },
        object : Handover.Timer {
            override fun schedule(delayMillis: Long, action: Runnable) {
                timeout = action
            }

            override fun cancel(action: Runnable) {
                if (timeout === action) timeout = null
            }
        },
        onStarted = { outcomes += "started" },
        onFailed = { outcomes += "failed $it" },
    )

    private fun answer(index: Int, error: Int? = null) = attempts[index].result(attempts[index], error)

    private fun startOne() {
        handover.start()
        answer(0)
    }

    @Test
    fun theOldOneStopsOnlyAfterTheReplacementStarts() {
        startOne()
        handover.start()
        assertEquals(emptyList<Int>(), stopped)
        answer(1)
        assertEquals(listOf(0), stopped)
    }

    @Test
    fun aFailedReplacementLeavesTheOldOneRunning() {
        startOne()
        handover.start()
        answer(1, 4)
        assertEquals(emptyList<Int>(), stopped)
        assertEquals(listOf("started", "failed 4"), outcomes)
        handover.stop()
        assertEquals(listOf(0), stopped)
    }

    @Test
    fun withNoRoomForTwoTheOldOneIsStoppedFirst() {
        startOne()
        handover.start()
        answer(1, Handover.TOO_MANY_ADVERTISERS)
        assertEquals(listOf(0), stopped)
        answer(2)
        assertEquals(listOf("started", "started"), outcomes)
    }

    @Test
    fun reportsWhetherAnythingMayStillBeOnAir() {
        assertEquals(false, handover.isActive)
        startOne()
        handover.start()
        answer(1, 4)
        assertEquals(true, handover.isActive)
        handover.stop()
        assertEquals(false, handover.isActive)
    }

    @Test
    fun anAdvertisementTurnedOffIsReported() {
        startOne()
        answer(0, Handover.LOST)
        assertEquals(false, handover.isActive)
        assertEquals(listOf(0), stopped)
        assertEquals(listOf("started", "failed -2"), outcomes)
    }

    @Test
    fun losingTheOldOneDuringARestartWaitsForTheReplacement() {
        startOne()
        handover.start()
        answer(0, Handover.LOST)
        assertEquals(listOf("started"), outcomes)
        answer(1)
        assertEquals(true, handover.isActive)
        assertEquals(listOf("started", "started"), outcomes)
    }

    @Test
    fun silenceIsAFailureAndALateAnswerIsIgnored() {
        handover.start()
        timeout!!.run()
        answer(0)
        assertEquals(listOf(0), stopped)
        assertEquals(listOf("failed -1"), outcomes)
    }

    @Test
    fun stopAlsoCancelsAnAttemptInProgress() {
        startOne()
        handover.start()
        handover.stop()
        assertEquals(listOf(1, 0), stopped)
        assertEquals(null, timeout)
    }
}
