package org.onebusaway.pocket.model

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.onebusaway.pocket.core.ArrivalStatus

class ArrivalRowTest {
    private val formatter = ArrivalFormatter(SEATTLE, XmlStrings, RiderFormats.US)

    private fun time(unix: Long) = formatter.time(unix)

    @Test fun formatsTimesInTheAgencysZone() {
        assertEquals("8:52 PM", time(EVENING))
    }

    @Test fun aBusDueNowSaysNow() {
        val row = formatter.row(item(predicted = EVENING + 180, minutes = 0, status = ArrivalStatus.Early(3u)))
        assertEquals("now", row.minutes)
        assertNull(row.minutesNumber)
    }

    @Test fun aBusThatJustLeftAlsoSaysNow() {
        assertEquals("now", formatter.row(item(minutes = -2)).minutes)
    }

    @Test fun minutesAway() {
        val row = formatter.row(item(minutes = 4, status = ArrivalStatus.OnTime))
        assertEquals("4 min", row.minutes)
        assertEquals("4", row.minutesNumber)
        assertEquals("1 min", formatter.row(item(minutes = 1, status = ArrivalStatus.OnTime)).minutes)
    }

    @Test fun earlyShowsThePredictedTimeAndHowEarly() {
        val predicted = EVENING + 60
        val row = formatter.row(item(scheduled = EVENING + 240, predicted = predicted, minutes = 1, status = ArrivalStatus.Early(3u)))
        assertEquals("${time(predicted)} · 3 min early", row.detail)
        assertEquals("3 min early", row.status)
        assertEquals(ArrivalTone.Early, row.tone)
        assertEquals(ArrivalTone.Early, row.minutesTone)
    }

    @Test fun late() {
        val predicted = EVENING + 540
        val row = formatter.row(item(scheduled = EVENING + 360, predicted = predicted, minutes = 9, status = ArrivalStatus.Late(3u)))
        assertEquals("${time(predicted)} · 3 min late", row.detail)
        assertEquals(ArrivalTone.Late, row.tone)
    }

    @Test fun onTimeAndScheduled() {
        val onTime = formatter.row(item(predicted = EVENING, status = ArrivalStatus.OnTime))
        assertEquals("8:52 PM · on time", onTime.detail)
        assertEquals(ArrivalTone.OnTime, onTime.tone)
        val scheduled = formatter.row(item(status = ArrivalStatus.Scheduled))
        assertEquals("8:52 PM · scheduled", scheduled.detail)
        assertEquals(ArrivalTone.Scheduled, scheduled.tone)
    }

    @Test fun frequentRoutesSayHowOften() {
        val row = formatter.row(item(status = ArrivalStatus.Frequent(10u)))
        assertEquals("8:52 PM · every 10 min", row.detail)
        assertEquals(ArrivalTone.Scheduled, row.tone)
    }

    @Test fun canceledIsStruckThroughWithNoMinutes() {
        val row = formatter.row(item(predicted = EVENING + 300, minutes = 20, status = ArrivalStatus.Canceled))
        assertTrue(row.isCanceled)
        assertEquals("—", row.minutes)
        assertNull(row.minutesNumber)
        assertEquals("Canceled · was 8:52 PM", row.detail)
        assertEquals(ArrivalTone.Early, row.tone)
        assertEquals(ArrivalTone.Muted, row.minutesTone)
    }

    @Test fun skippedStopsAreStruckThroughToo() {
        val row = formatter.row(item(minutes = 7, status = ArrivalStatus.Skipped))
        assertTrue(row.isCanceled)
        assertEquals("Not stopping here · was 8:52 PM", row.detail)
    }

    @Test fun talkBackReadsTheWholeRowAsOneSentence() {
        val early = formatter.row(item(predicted = EVENING, minutes = 0, status = ArrivalStatus.Early(3u)))
        assertEquals("E Line to Downtown Seattle, now, 3 minutes early", early.accessibilityLabel)
        val one = formatter.row(item(route = "21", headsign = "Westwood Village", predicted = EVENING, minutes = 1, status = ArrivalStatus.Late(1u)))
        assertEquals("21 to Westwood Village, in 1 minute, 1 minute late", one.accessibilityLabel)
        val scheduled = formatter.row(item(route = "10", headsign = "Capitol Hill", minutes = 16))
        assertEquals("10 to Capitol Hill, in 16 minutes, scheduled", scheduled.accessibilityLabel)
        val canceled = formatter.row(item(route = "D Line", headsign = "Uptown", minutes = 20, status = ArrivalStatus.Canceled))
        assertEquals("D Line to Uptown, canceled, was due at 8:52 PM", canceled.accessibilityLabel)
        val frequent = formatter.row(item(route = "C Line", headsign = "Alaska Junction", minutes = 2, status = ArrivalStatus.Frequent(1u)))
        assertEquals("C Line to Alaska Junction, in 2 minutes, every 1 minute", frequent.accessibilityLabel)
    }

    @Test fun routeBadgeUsesTheAgencysColors() {
        val row = formatter.row(item(color = "B21E28", textColor = "FFFFFF"))
        assertEquals(RouteBadgeColors(RGB(0xB2, 0x1E, 0x28), RGB.WHITE), row.badge)
    }

    @Test fun routeBadgePicksReadableTextWhenTheAgencyGivesNone() {
        assertEquals(RGB.BLACK, formatter.row(item(color = "FFDD00")).badge?.text)
        assertEquals(RGB.WHITE, formatter.row(item(color = "#003366")).badge?.text)
    }

    @Test fun routeBadgeReplacesAnUnreadableAgencyTextColor() {
        // Yellow on white: far below 4.5:1.
        assertEquals(RGB.BLACK, formatter.row(item(color = "FFFFFF", textColor = "FFFF00")).badge?.text)
    }

    @Test fun routeBadgeFallsBackToTheDefaultForMissingOrBadColors() {
        assertNull(formatter.row(item(color = null)).badge)
        assertNull(formatter.row(item(color = "red")).badge)
        assertNull(formatter.row(item(color = "12345")).badge)
    }

    @Test fun timesFollowTheRidersClock() {
        val twentyFour = ArrivalFormatter(SEATTLE, XmlStrings, RiderFormats(java.util.Locale.UK, "HH:mm", "d MMM"))
        assertEquals("20:52", twentyFour.time(EVENING))
    }

    @Test fun rowsHaveStableDistinctIDs() {
        val a = formatter.row(item(trip = "t1", scheduled = EVENING))
        val b = formatter.row(item(trip = "t1", scheduled = EVENING + 3600))
        assertEquals(a.id, formatter.row(item(trip = "t1", scheduled = EVENING, minutes = 5)).id)
        assertNotEquals(a.id, b.id)
    }

    @Test fun contrastMatchesWcag() {
        assertEquals(21.0, RGB.BLACK.contrast(RGB.WHITE), 0.01)
        assertEquals(1.0, RGB.WHITE.contrast(RGB.WHITE), 0.01)
    }
}
