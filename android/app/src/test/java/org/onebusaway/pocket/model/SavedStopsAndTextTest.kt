package org.onebusaway.pocket.model

import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.onebusaway.pocket.core.PocketException
import org.onebusaway.pocket.service.MemoryStore
import org.onebusaway.pocket.service.SavedStops

class SavedStopsTest {
    @Test fun startsEmpty() {
        val saved = SavedStops(MemoryStore())
        assertTrue(saved.ids.value.isEmpty())
        assertFalse(saved.contains("431"))
    }

    @Test fun savesInTheOrderTapped() {
        val saved = SavedStops(MemoryStore())
        saved.toggle("1108")
        saved.toggle("431")
        assertEquals(listOf("1108", "431"), saved.ids.value)
        assertTrue(saved.contains("431"))
    }

    @Test fun unsavingKeepsTheOthersInOrder() {
        val saved = SavedStops(MemoryStore())
        listOf("a", "b", "c").forEach(saved::toggle)
        saved.toggle("b")
        assertEquals(listOf("a", "c"), saved.ids.value)
    }

    @Test fun persistsAcrossLaunches() {
        val store = MemoryStore()
        SavedStops(store).apply {
            toggle("575")
            toggle("431")
        }
        assertEquals(listOf("575", "431"), SavedStops(store).ids.value)
    }

    @Test fun removeAllForgetsEverything() {
        val store = MemoryStore()
        val saved = SavedStops(store)
        saved.toggle("431")
        saved.removeAll()
        assertTrue(saved.ids.value.isEmpty())
        assertTrue(SavedStops(store).ids.value.isEmpty())
    }
}

class RiderTextTest {
    private val formats = RiderFormats.US

    @Test fun fileSizesInDecimalUnits() {
        assertEquals("0 bytes", fileSize(0, XmlStrings, formats))
        assertEquals("1 byte", fileSize(1, XmlStrings, formats))
        assertEquals("512 KB", fileSize(512_000, XmlStrings, formats))
        assertEquals("4.2 MB", fileSize(4_200_000, XmlStrings, formats))
        assertEquals("51.3 MB", fileSize(51_300_000, XmlStrings, formats))
        assertEquals("1.25 GB", fileSize(1_250_000_000, XmlStrings, formats))
    }

    @Test fun timeAgo() {
        val now = Instant.ofEpochSecond(EVENING)
        assertEquals("1 second ago", timeAgo(now, now, XmlStrings))
        assertEquals("12 seconds ago", timeAgo(now.minusSeconds(12), now, XmlStrings))
        assertEquals("1 minute ago", timeAgo(now.minusSeconds(90), now, XmlStrings))
        assertEquals("3 hours ago", timeAgo(now.minusSeconds(3 * 3600), now, XmlStrings))
        assertEquals("2 days ago", timeAgo(now.minusSeconds(2 * 86_400), now, XmlStrings))
    }

    @Test fun theCoresMessagesAreShownAsTheyAre() {
        assertEquals("Stop 12 isn't in this agency's schedule.", riderMessage(PocketException.UnknownStop("Stop 12 isn't in this agency's schedule."), XmlStrings))
        assertEquals("Something went wrong. Try again.", riderMessage(RuntimeException("x"), XmlStrings))
    }

    @Test fun noBusesNamesTheWindow() {
        assertEquals("No buses in the next 35 minutes.", ArrivalWindow.noBuses(XmlStrings))
    }

    @Test fun thePhonesOwnUnitsAreUsedWhenThereAreSome() {
        val units = object : UnitFormats {
            override fun ago(amount: Int, unit: java.time.temporal.ChronoUnit) = "$amount $unit"
            override fun bytes(value: Double, unit: ByteUnit, fractionDigits: Int) = "%.${fractionDigits}f $unit".format(java.util.Locale.US, value)
        }
        val formats = RiderFormats(java.util.Locale.US, "h:mm a", "MMM d", units)
        val now = java.time.Instant.ofEpochSecond(EVENING)
        assertEquals("3 Minutes", timeAgo(now.minusSeconds(200), now, XmlStrings, formats))
        assertEquals("2 Days", timeAgo(now.minusSeconds(2 * 86_400), now, XmlStrings, formats))
        assertEquals("51.3 Megabyte", fileSize(51_300_000, XmlStrings, formats))
        assertEquals("512 Kilobyte", fileSize(512_000, XmlStrings, formats))
        assertEquals("1 Byte", fileSize(1, XmlStrings, formats))
    }
}
