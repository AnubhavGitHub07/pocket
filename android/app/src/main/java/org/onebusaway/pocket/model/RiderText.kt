package org.onebusaway.pocket.model

import android.content.Context
import android.content.res.Resources
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes
import java.text.NumberFormat
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import org.onebusaway.pocket.R
import org.onebusaway.pocket.core.PocketException

/**
 * The app's words, from res/values/strings.xml. The models take one so
 * their text can be checked in JVM tests (which read strings.xml
 * directly).
 */
interface Strings {
    fun get(@StringRes id: Int, vararg args: Any): String

    fun plural(@PluralsRes id: Int, count: Int, vararg args: Any): String
}

/** The app's resources, in the rider's language. */
class ResourceStrings(private val context: Context) : Strings {
    private val resources: Resources get() = context.resources

    override fun get(id: Int, vararg args: Any): String =
        if (args.isEmpty()) resources.getString(id) else resources.getString(id, *args)

    override fun plural(id: Int, count: Int, vararg args: Any): String =
        resources.getQuantityString(id, count, *args)
}

/**
 * Times, dates and numbers written the rider's way. The patterns come from
 * Android (`DateFormat.getBestDateTimePattern`, which follows the
 * 12/24-hour setting) in the app, and are fixed in tests.
 */
class RiderFormats(
    val locale: Locale,
    private val timePattern: String,
    private val shortDayPattern: String,
) {
    /** "8:52 PM", "20:52": [unix] in [zone]. */
    fun time(unix: Long, zone: ZoneId): String =
        DateTimeFormatter.ofPattern(timePattern, locale).withZone(zone).format(Instant.ofEpochSecond(unix))

    /** "Nov 21". */
    fun shortDay(date: LocalDate): String = DateTimeFormatter.ofPattern(shortDayPattern, locale).format(date)

    fun number(value: Long): String = NumberFormat.getIntegerInstance(locale).format(value)

    fun decimal(value: Double, fractionDigits: Int): String =
        NumberFormat.getNumberInstance(locale).apply {
            minimumFractionDigits = fractionDigits
            maximumFractionDigits = fractionDigits
        }.format(value)

    /** "40%". */
    fun percent(fraction: Double): String =
        NumberFormat.getPercentInstance(locale).apply { maximumFractionDigits = 0 }.format(fraction)

    companion object {
        /** US English, 12-hour: for tests. */
        val US = RiderFormats(Locale.US, "h:mm a", "MMM d")

        /** The phone's language and clock setting. */
        fun device(context: Context): RiderFormats {
            val locale = context.resources.configuration.locales[0] ?: Locale.getDefault()
            val skeleton = if (android.text.format.DateFormat.is24HourFormat(context)) "Hm" else "hm"
            return RiderFormats(
                locale,
                android.text.format.DateFormat.getBestDateTimePattern(locale, skeleton),
                android.text.format.DateFormat.getBestDateTimePattern(locale, "MMMd"),
            )
        }
    }
}

/** "4.2 MB", "0 bytes": decimal units, as a phone's storage settings count. */
fun fileSize(bytes: Long, strings: Strings, formats: RiderFormats): String = when {
    bytes < 1_000 -> strings.plural(R.plurals.file_size_bytes, bytes.toInt(), formats.number(bytes))
    bytes < 1_000_000 -> strings.get(R.string.file_size_kb, formats.number(Math.round(bytes / 1_000.0)))
    bytes < 1_000_000_000 -> strings.get(R.string.file_size_mb, formats.decimal(bytes / 1_000_000.0, 1))
    else -> strings.get(R.string.file_size_gb, formats.decimal(bytes / 1_000_000_000.0, 2))
}

/** "2 minutes ago": how long before [now] [then] was (at least a second). */
fun timeAgo(then: Instant, now: Instant, strings: Strings): String {
    val seconds = maxOf(1L, now.epochSecond - then.epochSecond)
    return when {
        seconds < 60 -> strings.plural(R.plurals.seconds_ago, seconds.toInt(), seconds.toInt())
        seconds < 3_600 -> (seconds / 60).toInt().let { strings.plural(R.plurals.minutes_ago, it, it) }
        seconds < 86_400 -> (seconds / 3_600).toInt().let { strings.plural(R.plurals.hours_ago, it, it) }
        else -> (seconds / 86_400).toInt().let { strings.plural(R.plurals.days_ago, it, it) }
    }
}

/**
 * What to tell a rider when something fails. The core's messages are
 * written for riders already (in English, for now).
 */
fun riderMessage(error: Throwable, strings: Strings): String {
    val message = (error as? PocketException)?.message
    return if (message.isNullOrBlank()) strings.get(R.string.error_generic) else message
}
