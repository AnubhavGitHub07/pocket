package org.onebusaway.pocket.model

import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import org.onebusaway.pocket.core.FeedStatus

/**
 * How old the downloaded schedule is: whether to download a new one, and
 * whether it has run out (its last day of service is past), when its times
 * are surely wrong. Agencies publish new schedules often, and live updates
 * for trips the old one doesn't have are dropped, so buses vanish.
 */
class ScheduleAge(status: FeedStatus, val now: Instant) {
    val lastServiceDate: Long? = status.lastServiceDate
    val importedAt: Instant = Instant.ofEpochSecond(status.importedAt)

    /** The agency's time zone: service days are its days. */
    val zone: ZoneId = status.zone

    /** The last day of service is past. */
    val hasEnded: Boolean
        get() = lastServiceDate?.let { it < dateKey(now, zone) } ?: false

    /** A week old, or about to run out (and not downloaded today). */
    val needsUpdate: Boolean
        get() {
            val age = Duration.between(importedAt, now)
            if (age >= UPDATE_AFTER) return true
            val last = lastServiceDate ?: return false
            if (age < RETRY_ENDED_AFTER) return false
            return last <= dateKey(now.plus(UPDATE_BEFORE_END), zone)
        }

    /** The last day of service, as a date. */
    val lastServiceDay: LocalDate?
        get() = lastServiceDate?.let {
            runCatching { LocalDate.of((it / 10_000).toInt(), (it / 100 % 100).toInt(), (it % 100).toInt()) }.getOrNull()
        }

    companion object {
        /** Download a new schedule once the old one is this old… */
        val UPDATE_AFTER: Duration = Duration.ofDays(7)

        /** …or this close to its last day of service. */
        val UPDATE_BEFORE_END: Duration = Duration.ofDays(2)

        /**
         * But not for its last day if it was downloaded this recently: an
         * agency still serving a schedule that has run out would otherwise
         * be downloaded again every hour (and on each launch).
         */
        val RETRY_ENDED_AFTER: Duration = Duration.ofDays(1)

        /** The day [instant] falls on in [zone], as `YYYYMMDD` (how the core gives dates). */
        fun dateKey(instant: Instant, zone: ZoneId): Long {
            val day = instant.atZone(zone).toLocalDate()
            return day.year * 10_000L + day.monthValue * 100L + day.dayOfMonth
        }
    }
}
