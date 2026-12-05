package org.onebusaway.pocket.model

import java.time.ZoneId
import kotlin.math.pow
import org.onebusaway.pocket.R
import org.onebusaway.pocket.core.ArrivalItem
import org.onebusaway.pocket.core.ArrivalStatus
import org.onebusaway.pocket.core.FeedStatus

/** A colour as 8-bit sRGB components. */
data class RGB(val red: Int, val green: Int, val blue: Int) {
    /** WCAG relative luminance, 0 (black) to 1 (white). */
    val luminance: Double
        get() {
            fun channel(c: Int): Double {
                val v = c / 255.0
                return if (v <= 0.03928) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
            }
            return 0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
        }

    /** WCAG contrast ratio with [other], 1 to 21. */
    fun contrast(other: RGB): Double {
        val (a, b) = luminance to other.luminance
        return (maxOf(a, b) + 0.05) / (minOf(a, b) + 0.05)
    }

    /** As an opaque ARGB int, for Compose's `Color(Int)`. */
    val argb: Int get() = (0xFF shl 24) or (red shl 16) or (green shl 8) or blue

    companion object {
        val WHITE = RGB(0xFF, 0xFF, 0xFF)
        val BLACK = RGB(0, 0, 0)

        /** Parses GTFS's `RRGGBB` (a leading `#` is tolerated). */
        fun fromHex(hex: String): RGB? {
            val text = hex.trim().removePrefix("#")
            if (text.length != 6) return null
            val value = text.toIntOrNull(16) ?: return null
            return RGB(value shr 16 and 0xFF, value shr 8 and 0xFF, value and 0xFF)
        }
    }
}

/** A route badge's colours, from the agency's feed. */
data class RouteBadgeColors(val background: RGB, val text: RGB)

/** How a row's text is coloured: the status colours, plus muted grey. */
enum class ArrivalTone { Early, Late, OnTime, Scheduled, Muted }

/** One arrival, ready to show: "E Line · Downtown Seattle · 8:52 PM · 3 min early · now". */
data class ArrivalRow(
    val id: String,
    val route: String,
    /** `null`: the route has no colour of its own; use the default badge. */
    val badge: RouteBadgeColors?,
    val headsign: String,
    /** "9:01 PM · 3 min late". */
    val detail: String,
    /** How it's running, without the time: "3 min late". For a canceled bus, the same as [detail]. */
    val status: String,
    val tone: ArrivalTone,
    /** "now", "4 min", or "—" when canceled. */
    val minutes: String,
    /** The number in [minutes] ("4"), drawn large; null for "now" and "—". */
    val minutesNumber: String?,
    val minutesTone: ArrivalTone,
    /** Canceled, or not stopping here: drawn struck through. */
    val isCanceled: Boolean,
    /** The whole row as one sentence: "E Line to Downtown Seattle, in 4 minutes, 3 minutes late". */
    val accessibilityLabel: String,
)

/** The agency's time zone (the phone's, if the feed's is unknown): its times and service days are in it. */
val FeedStatus.zone: ZoneId
    get() = runCatching { ZoneId.of(timezone) }.getOrDefault(ZoneId.systemDefault())

/** Turns the core's arrivals into rows, in the agency's time zone and the rider's language. */
class ArrivalFormatter(
    val zone: ZoneId,
    val strings: Strings,
    val formats: RiderFormats,
) {
    /** "8:52 PM", "20:52". */
    fun time(unix: Long): String = formats.time(unix, zone)

    fun row(item: ArrivalItem): ArrivalRow {
        val id = "${item.tripId}@${item.scheduledTime}"
        val route = item.routeName
        val headsign = item.headsign
        val due = item.minutesUntil <= 0
        val away = item.minutesUntil.toInt()
        val status = item.status

        if (status is ArrivalStatus.Canceled || status is ArrivalStatus.Skipped) {
            val scheduled = time(item.scheduledTime)
            val canceled = status is ArrivalStatus.Canceled
            val detail = strings.get(
                if (canceled) R.string.arrival_canceled else R.string.arrival_skipped,
                scheduled,
            )
            return ArrivalRow(
                id = id, route = route, badge = badge(item), headsign = headsign,
                detail = detail, status = detail, tone = ArrivalTone.Early,
                minutes = "—", minutesNumber = null, minutesTone = ArrivalTone.Muted, isCanceled = true,
                accessibilityLabel = strings.get(
                    if (canceled) R.string.arrival_canceled_spoken else R.string.arrival_skipped_spoken,
                    route, headsign, scheduled,
                ),
            )
        }

        val shown = time(item.predictedTime ?: item.scheduledTime)
        val text: String
        val spoken: String
        val tone: ArrivalTone
        when (status) {
            is ArrivalStatus.Early -> {
                val m = status.minutes.toInt()
                text = strings.get(R.string.status_early, m)
                spoken = strings.plural(R.plurals.status_early_spoken, m, m)
                tone = ArrivalTone.Early
            }
            is ArrivalStatus.Late -> {
                val m = status.minutes.toInt()
                text = strings.get(R.string.status_late, m)
                spoken = strings.plural(R.plurals.status_late_spoken, m, m)
                tone = ArrivalTone.Late
            }
            ArrivalStatus.OnTime -> {
                text = strings.get(R.string.status_on_time)
                spoken = text
                tone = ArrivalTone.OnTime
            }
            is ArrivalStatus.Frequent -> {
                val m = status.everyMinutes.toInt()
                text = strings.get(R.string.status_frequent, m)
                spoken = strings.plural(R.plurals.status_frequent_spoken, m, m)
                tone = ArrivalTone.Scheduled
            }
            else -> {
                text = strings.get(R.string.status_scheduled)
                spoken = text
                tone = ArrivalTone.Scheduled
            }
        }
        val now = strings.get(R.string.arrival_now)
        val spokenWhen = if (due) now else strings.plural(R.plurals.arrival_in_minutes_spoken, away, away)
        val number = formats.number(away.toLong())
        return ArrivalRow(
            id = id, route = route, badge = badge(item), headsign = headsign,
            detail = strings.get(R.string.arrival_detail, shown, text),
            status = text,
            tone = tone,
            minutes = if (due) now else strings.get(R.string.arrival_minutes, number),
            minutesNumber = if (due) null else number,
            minutesTone = tone,
            isCanceled = false,
            accessibilityLabel = strings.get(R.string.arrival_spoken, route, headsign, spokenWhen, spoken),
        )
    }

    private fun badge(item: ArrivalItem): RouteBadgeColors? {
        val background = item.routeColor?.let(RGB::fromHex) ?: return null
        // The agency's text colour if it's readable (WCAG AA), or whichever
        // of black and white reads better on the background.
        val readable = if (background.luminance > 0.179) RGB.BLACK else RGB.WHITE
        val text = item.routeTextColor?.let(RGB::fromHex)?.takeIf { it.contrast(background) >= 4.5 } ?: readable
        return RouteBadgeColors(background, text)
    }
}
