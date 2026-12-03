package org.onebusaway.pocket.model

import java.net.URI
import java.net.URLDecoder
import java.net.URLEncoder
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.CancellationException
import org.onebusaway.pocket.core.ArrivalItem
import org.onebusaway.pocket.core.RealtimeStatus
import org.onebusaway.pocket.service.PocketService

/** What the home screen widget shows: the iPhone widget's `StopWidgetContent`. */
sealed interface StopWidgetContent {
    /** No agency set up yet: "Open OBA Pocket to set up your city". */
    data object NotSetUp : StopWidgetContent

    /** "Save a stop in OBA Pocket to see it here". */
    data object NoSavedStops : StopWidgetContent

    /** The stop's times couldn't be read. */
    data class Unavailable(val stopId: String) : StopWidgetContent

    /** A stop and its next buses (none soon, if `rows` is empty). */
    data class Board(val board: StopWidgetBoard) : StopWidgetContent

    /** Where a tap goes: the stop on the map, or (null) just the app. */
    val link: String?
        get() = when (this) {
            is Board -> PocketLink.stop(board.stopId)
            is Unavailable -> PocketLink.stop(stopId)
            NotSetUp, NoSavedStops -> null
        }
}

/** A stop's next buses, as of one refresh. */
data class StopWidgetBoard(
    val stopId: String,
    val title: String,
    /** Buses not yet gone, soonest first. */
    val rows: List<ArrivalRow>,
    /** The times include real-time predictions. */
    val isLive: Boolean,
    /** When the times were fetched ("8:52 PM"): widgets refresh only now and then, so it always says. */
    val asOf: String,
) {
    /** The first bus that's coming (not canceled), and the rest after it; null if none is. */
    fun split(): Pair<ArrivalRow, List<ArrivalRow>>? {
        val index = rows.indexOfFirst { !it.isCanceled }
        if (index < 0) return null
        return rows[index] to rows.filterIndexed { i, _ -> i != index }
    }
}

/**
 * Builds what the widget shows, from the shared schedule (read-only) and
 * My Stops. The iPhone widget's `StopWidgetTimeline`, but one entry per
 * refresh: Android redraws widgets when the app asks, not on a timeline.
 */
class StopWidgetTimeline(
    /** The shared schedule, read-only; null if it can't be opened. */
    private val service: PocketService?,
    /** My Stops, in order. */
    private val savedStopIds: List<String>,
    private val strings: Strings,
    private val formats: RiderFormats,
    private val deviceZone: ZoneId = ZoneId.systemDefault(),
) {
    /** The chosen stop ([chosen]) while it's saved, else the first saved stop. */
    suspend fun content(chosen: String?, now: Instant): StopWidgetContent {
        val service = service ?: return StopWidgetContent.NotSetUp
        if (!safely { service.isSetUp() }.let { it == true }) return StopWidgetContent.NotSetUp
        val stopId = chosen?.takeIf { it in savedStopIds } ?: savedStopIds.firstOrNull()
            ?: return StopWidgetContent.NoSavedStops
        val board = safely { service.arrivals(listOf(stopId), now, ArrivalWindow.MINUTES).firstOrNull() }
            ?: return StopWidgetContent.Unavailable(stopId)
        val status = safely { service.feedStatus() }
        val formatter = ArrivalFormatter(status?.zone ?: deviceZone, strings, formats)
        return StopWidgetContent.Board(
            StopWidgetBoard(
                stopId = stopId,
                title = board.stopName,
                rows = rows(board.arrivals, now, formatter),
                isLive = board.realtime == RealtimeStatus.Available,
                asOf = formatter.time(now.epochSecond),
            ),
        )
    }

    private suspend fun <T> safely(block: suspend () -> T): T? = try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        null
    }

    companion object {
        /** The most buses (not counting canceled ones) any size shows. */
        const val SHOWN_BUSES = 4

        /** The buses still to come at [at], up to [SHOWN_BUSES] of them. */
        fun rows(arrivals: List<ArrivalItem>, at: Instant, formatter: ArrivalFormatter): List<ArrivalRow> {
            val rows = mutableListOf<ArrivalRow>()
            var buses = 0
            for (item in arrivals) {
                val counted = item.counted(at)
                if (counted.minutesUntil < 0) continue
                val row = formatter.row(counted)
                rows += row
                if (!row.isCanceled) buses += 1
                if (buses == SHOWN_BUSES) break
            }
            return rows
        }
    }
}

/** This arrival with its minutes counted from [at], rounded as the core rounds them. */
fun ArrivalItem.counted(at: Instant): ArrivalItem {
    val seconds = (predictedTime ?: scheduledTime) - at.epochSecond
    val minutes = if (seconds >= 0) (seconds + 30) / 60 else -((-seconds + 30) / 60)
    return copy(minutesUntil = minutes)
}

/** Links into the app, such as the widget's: `obapocket://stop?id=431` opens the map on stop 431. */
object PocketLink {
    const val SCHEME = "obapocket"

    /** Opens the map with [stopId] selected. */
    fun stop(stopId: String): String = "$SCHEME://stop?id=${URLEncoder.encode(stopId, Charsets.UTF_8)}"

    /** The stop a [stop] link opens, or null for any other link. */
    fun stopId(link: String?): String? {
        val uri = link?.let { runCatching { URI(it) }.getOrNull() } ?: return null
        if (uri.scheme != SCHEME || uri.host != "stop") return null
        val id = uri.rawQuery.orEmpty().split('&')
            .map { it.split('=', limit = 2) }
            .firstOrNull { it.size == 2 && it[0] == "id" }
            ?.let { URLDecoder.decode(it[1], Charsets.UTF_8) }
        return id?.takeIf { it.isNotEmpty() }
    }
}
