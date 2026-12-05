package org.onebusaway.pocket.model

import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test
import org.onebusaway.pocket.core.PocketException
import org.onebusaway.pocket.core.RealtimeCheck
import org.onebusaway.pocket.core.RealtimeStatus

class SettingsModelTest {
    private val service = FakePocketService(setUp = true)

    private fun settings() = SettingsModel(service, XmlStrings, RiderFormats.US, now = { eveningInstant }, deviceZone = SEATTLE)

    @Test fun showsTheFeed() = runTest {
        val settings = settings()
        settings.load()
        val state = settings.state.value
        assertEquals("King County Metro", state.agencyName)
        assertEquals("Real-time working · fetched 12 seconds ago", settings.realtimeLine())
        assertEquals("Updated today, 7:52 PM", state.scheduleLine)
        assertEquals("51.3 MB", state.storage)
    }

    @Test fun realtimeLines() = runTest {
        val settings = settings()
        service.feedStatus = service.feedStatus.copy(lastRealtime = RealtimeCheck(EVENING - 120, RealtimeStatus.Unavailable("Live times aren’t available right now.")))
        settings.load()
        assertEquals("Live times aren’t available right now. · checked 2 minutes ago", settings.realtimeLine())
        service.feedStatus = service.feedStatus.copy(lastRealtime = RealtimeCheck(EVENING - 7_200, RealtimeStatus.Available))
        settings.load()
        assertEquals("Real-time working · fetched 2 hours ago", settings.realtimeLine())
        service.feedStatus = service.feedStatus.copy(lastRealtime = RealtimeCheck(EVENING, RealtimeStatus.NotConfigured))
        settings.load()
        assertEquals("No real-time: times come from the schedule", settings.realtimeLine())
        service.feedStatus = service.feedStatus.copy(lastRealtime = null)
        settings.load()
        assertEquals("Real-time not checked yet", settings.realtimeLine())
    }

    @Test fun theFetchTimeKeepsCountingWhileSettingsIsOpen() = runTest {
        var clock = eveningInstant
        val settings = SettingsModel(service, XmlStrings, RiderFormats.US, now = { clock }, deviceZone = SEATTLE)
        settings.load()
        assertEquals("Real-time working · fetched 12 seconds ago", settings.realtimeLine())
        clock = clock.plusSeconds(60)
        assertEquals("Real-time working · fetched 1 minute ago", settings.realtimeLine())
    }

    @Test fun aFetchThisMomentIsJustNow() = runTest {
        val settings = settings()
        // Even a moment ahead of the phone's clock.
        service.feedStatus = service.feedStatus.copy(lastRealtime = RealtimeCheck(EVENING + 1, RealtimeStatus.Available))
        settings.load()
        assertEquals("Real-time working · fetched just now", settings.realtimeLine())
    }

    @Test fun olderSchedulesShowTheirDate() = runTest {
        service.feedStatus = service.feedStatus.copy(importedAt = EVENING - 86_400)
        val settings = settings()
        settings.load()
        assertEquals("Updated yesterday, 8:52 PM", settings.state.value.scheduleLine)
        service.feedStatus = service.feedStatus.copy(importedAt = EVENING - 10 * 86_400)
        settings.load()
        assertEquals("Updated Nov 21, 8:52 PM", settings.state.value.scheduleLine)
    }

    @Test fun agencyWithoutANameFallsBackToTheFeedsHost() = runTest {
        service.feedStatus = service.feedStatus.copy(agencyName = null)
        val settings = settings()
        settings.load()
        assertEquals("metro.kingcounty.gov", settings.state.value.agencyName)
    }

    @Test fun anUnreadableFeedSaysWhy() = runTest {
        service.failure = PocketException.NotSetUp("OneBusAway Pocket isn't set up yet. Choose your transit agency to start.")
        val settings = settings()
        settings.load()
        assertEquals("OneBusAway Pocket isn't set up yet. Choose your transit agency to start.", settings.state.value.problem)
    }

    @Test fun updateNowRunsSetupWithTheSavedLinksAndTellsTheMap() = runTest {
        service.savedConfig = SEATTLE_PRESET
        val settings = settings()
        var updated = 0
        settings.onUpdated = { updated += 1 }
        settings.load()
        settings.updateNow()
        assertEquals(listOf(SEATTLE_PRESET), service.setupConfigs)
        assertEquals(1, updated)
        assertNull(settings.state.value.updateFailure)
        assertFalse(settings.isUpdating)
    }

    @Test fun aFailedUpdateSaysWhy() = runTest {
        service.savedConfig = SEATTLE_PRESET
        service.setupScript = { _, _ -> throw PocketException.Offline("Couldn't connect. Check your internet connection and try again.") }
        val settings = settings()
        var updated = 0
        settings.onUpdated = { updated += 1 }
        settings.updateNow()
        assertEquals("Couldn't connect. Check your internet connection and try again.", settings.state.value.updateFailure)
        assertEquals(0, updated)
    }

    @Test fun withoutSavedLinksThereIsNothingToUpdate() = runTest {
        val settings = settings()
        settings.updateNow()
        assertEquals(emptyList<Any>(), service.setupConfigs)
    }
}
