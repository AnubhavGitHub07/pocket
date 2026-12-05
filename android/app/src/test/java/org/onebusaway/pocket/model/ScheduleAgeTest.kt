package org.onebusaway.pocket.model

import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** [EVENING] is 8:52 PM on Dec 1, 2026 in Seattle: already Dec 2 in UTC. */
class ScheduleAgeTest {
    private fun age(importedDaysAgo: Double = 1.0, lastServiceDate: Long? = 20270301): ScheduleAge {
        val status = FakePocketService.status().copy(
            importedAt = EVENING - (importedDaysAgo * 86_400).toLong(),
            lastServiceDate = lastServiceDate,
        )
        return ScheduleAge(status, eveningInstant)
    }

    @Test fun aFreshScheduleWithMonthsLeftIsLeftAlone() {
        assertFalse(age().needsUpdate)
        assertFalse(age().hasEnded)
    }

    @Test fun aWeekOldScheduleUpdates() {
        assertFalse(age(importedDaysAgo = 6.9).needsUpdate)
        assertTrue(age(importedDaysAgo = 7.0).needsUpdate)
    }

    @Test fun aScheduleTwoDaysFromItsLastDayUpdates() {
        assertTrue(age(lastServiceDate = 20261203).needsUpdate)
        assertFalse(age(lastServiceDate = 20261204).needsUpdate)
    }

    @Test fun oneThatRanOutIsDownloadedAgainAtMostDaily() {
        // The agency still serves a schedule that has run out.
        assertFalse(age(importedDaysAgo = 0.5, lastServiceDate = 20261130).needsUpdate)
        assertTrue(age(importedDaysAgo = 0.5, lastServiceDate = 20261130).hasEnded)
        assertTrue(age(importedDaysAgo = 1.0, lastServiceDate = 20261130).needsUpdate)
    }

    @Test fun itRunsOutAfterItsLastDayInTheAgencysTimeZone() {
        // Dec 1 is still today in Seattle.
        assertFalse(age(lastServiceDate = 20261201).hasEnded)
        assertTrue(age(lastServiceDate = 20261130).hasEnded)
    }

    @Test fun withoutALastDayOnlyItsAgeCounts() {
        assertFalse(age(lastServiceDate = null).needsUpdate)
        assertFalse(age(lastServiceDate = null).hasEnded)
        assertTrue(age(importedDaysAgo = 30.0, lastServiceDate = null).needsUpdate)
    }

    @Test fun theLastDayIsThatDay() {
        assertEquals(LocalDate.of(2026, 11, 30), age(lastServiceDate = 20261130).lastServiceDay)
    }

    @Test fun dateKeysAreTheAgencysDay() {
        assertEquals(20261201L, ScheduleAge.dateKey(eveningInstant, SEATTLE))
        assertEquals(20261202L, ScheduleAge.dateKey(eveningInstant, java.time.ZoneOffset.UTC))
    }
}
