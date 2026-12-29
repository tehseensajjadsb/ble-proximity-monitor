package dev.proximity.phone.service

import org.junit.Assert.assertEquals
import org.junit.Test

class AwakeBudgetTest {
    private var time = 1_000L
    private val budget = AwakeBudget { time }

    @Test
    fun coversTheWaitWithAMargin() = assertEquals(20_000L, budget.grant(15_000))

    @Test
    fun runsOutAfterTenMinutesOfFailuresAndRecovers() {
        budget.grant(5_000)
        time += AwakeBudget.LIMIT_MILLIS - 3_000
        assertEquals(3_000L, budget.grant(60_000))
        time += 10_000
        assertEquals(0L, budget.grant(60_000))
        budget.reset()
        assertEquals(65_000L, budget.grant(60_000))
    }
}
