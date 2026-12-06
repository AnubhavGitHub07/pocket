package org.onebusaway.pocket.model

import android.content.Context
import android.content.res.Resources
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes
import java.text.NumberFormat
import java.time.Instant
import java.time.temporal.ChronoUnit
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.DecimalStyle
import java.util.Locale
import org.onebusaway.pocket.R
import org.onebusaway.pocket.core.PocketException
import org.onebusaway.pocket.core.RealtimeProblem
import org.onebusaway.pocket.core.realtimeProblemMessage
import org.onebusaway.pocket.core.riderMessage as coreRiderMessage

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
 * 12/24-hour setting) in the app, and are fixed in tests. In the app they
 * follow the phone's settings as they change ([current] is asked each time),
 * so a new language takes effect without restarting.
 */
class RiderFormats(private val current: () -> Spec) {
    constructor(locale: Locale, timePattern: String, shortDayPattern: String, units: UnitFormats? = null) :
        this(Spec(locale, timePattern, shortDayPattern, units).let { spec -> { spec } })

    /** One language and clock setting's formats. */
    class Spec(
        val locale: Locale,
        val timePattern: String,
        val shortDayPattern: String,
        /** The phone's own wording for "2 minutes ago" and "51.3 MB" (null in tests: English strings). */
        val units: UnitFormats?,
    ) {
        /**
         * The language's own digits, as its numbers have (Arabic's ٠١٢, Persian's
         * ۰۱۲): java.time writes 0-9 unless asked, which would mix "11:28" with "٣ د".
         */
        internal val digits: DecimalStyle = DecimalStyle.of(locale)
    }

    val locale: Locale get() = current().locale
    val units: UnitFormats? get() = current().units

    /** "8:52 PM", "20:52": [unix] in [zone]. */
    fun time(unix: Long, zone: ZoneId): String = current().let {
        DateTimeFormatter.ofPattern(it.timePattern, it.locale).withDecimalStyle(it.digits).withZone(zone)
            .format(Instant.ofEpochSecond(unix))
    }

    /** "Nov 21". */
    fun shortDay(date: LocalDate): String = current().let {
        DateTimeFormatter.ofPattern(it.shortDayPattern, it.locale).withDecimalStyle(it.digits).format(date)
    }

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

        /** The phone's language and clock setting, as they are at each use. */
        fun device(context: Context): RiderFormats {
            var cached: Pair<Pair<Locale, Boolean>, Spec>? = null
            return RiderFormats {
                val locale = context.resources.configuration.locales[0] ?: Locale.getDefault()
                val is24 = android.text.format.DateFormat.is24HourFormat(context)
                val key = locale to is24
                cached?.takeIf { it.first == key }?.second ?: Spec(
                    locale,
                    android.text.format.DateFormat.getBestDateTimePattern(locale, if (is24) "Hm" else "hm"),
                    android.text.format.DateFormat.getBestDateTimePattern(locale, "MMMd"),
                    IcuUnitFormats(locale),
                ).also { cached = key to it }
            }
        }
    }
}

/**
 * "2 minutes ago" and "51.3 MB" in the rider's language. Like the iPhone
 * app (which uses `RelativeDateTimeFormatter` and `ByteCountFormatter`),
 * the app uses the phone's formatters, which know every language's
 * grammar; the strings in `strings.xml` are only the tests' English.
 */
interface UnitFormats {
    fun ago(amount: Int, unit: ChronoUnit): String

    /** [value] [unit]s, with [fractionDigits] decimals. */
    fun bytes(value: Double, unit: ByteUnit, fractionDigits: Int): String
}

enum class ByteUnit { Byte, Kilobyte, Megabyte, Gigabyte }

/** [UnitFormats] from Android's ICU. */
class IcuUnitFormats(private val locale: Locale) : UnitFormats {
    override fun ago(amount: Int, unit: ChronoUnit): String {
        val relative = when (unit) {
            ChronoUnit.SECONDS -> android.icu.text.RelativeDateTimeFormatter.RelativeUnit.SECONDS
            ChronoUnit.MINUTES -> android.icu.text.RelativeDateTimeFormatter.RelativeUnit.MINUTES
            ChronoUnit.HOURS -> android.icu.text.RelativeDateTimeFormatter.RelativeUnit.HOURS
            else -> android.icu.text.RelativeDateTimeFormatter.RelativeUnit.DAYS
        }
        return android.icu.text.RelativeDateTimeFormatter.getInstance(android.icu.util.ULocale.forLocale(locale))
            .format(amount.toDouble(), android.icu.text.RelativeDateTimeFormatter.Direction.LAST, relative)
    }

    override fun bytes(value: Double, unit: ByteUnit, fractionDigits: Int): String {
        val measure = when (unit) {
            ByteUnit.Byte -> android.icu.util.MeasureUnit.BYTE
            ByteUnit.Kilobyte -> android.icu.util.MeasureUnit.KILOBYTE
            ByteUnit.Megabyte -> android.icu.util.MeasureUnit.MEGABYTE
            ByteUnit.Gigabyte -> android.icu.util.MeasureUnit.GIGABYTE
        }
        val number = android.icu.text.NumberFormat.getNumberInstance(locale).apply {
            minimumFractionDigits = fractionDigits
            maximumFractionDigits = fractionDigits
        }
        // Whole bytes read in full ("512 bytes"); larger units abbreviated, as iOS does.
        val width = if (unit == ByteUnit.Byte) {
            android.icu.text.MeasureFormat.FormatWidth.WIDE
        } else {
            android.icu.text.MeasureFormat.FormatWidth.SHORT
        }
        return android.icu.text.MeasureFormat.getInstance(locale, width, number)
            .format(android.icu.util.Measure(value, measure))
    }
}

/** "4.2 MB", "0 bytes": decimal units, as a phone's storage settings count. */
fun fileSize(bytes: Long, strings: Strings, formats: RiderFormats): String = formats.units?.let { units ->
    when {
        bytes < 1_000 -> units.bytes(bytes.toDouble(), ByteUnit.Byte, 0)
        bytes < 1_000_000 -> units.bytes(Math.round(bytes / 1_000.0).toDouble(), ByteUnit.Kilobyte, 0)
        bytes < 1_000_000_000 -> units.bytes(bytes / 1_000_000.0, ByteUnit.Megabyte, 1)
        else -> units.bytes(bytes / 1_000_000_000.0, ByteUnit.Gigabyte, 2)
    }
} ?: when {
    bytes < 1_000 -> strings.plural(R.plurals.file_size_bytes, bytes.toInt(), formats.number(bytes))
    bytes < 1_000_000 -> strings.get(R.string.file_size_kb, formats.number(Math.round(bytes / 1_000.0)))
    bytes < 1_000_000_000 -> strings.get(R.string.file_size_mb, formats.decimal(bytes / 1_000_000.0, 1))
    else -> strings.get(R.string.file_size_gb, formats.decimal(bytes / 1_000_000_000.0, 2))
}

/** "2 minutes ago": how long before [now] [then] was (at least a second). */
fun timeAgo(then: Instant, now: Instant, strings: Strings, formats: RiderFormats? = null): String {
    val seconds = maxOf(1L, now.epochSecond - then.epochSecond)
    formats?.units?.let { units ->
        return when {
            seconds < 60 -> units.ago(seconds.toInt(), ChronoUnit.SECONDS)
            seconds < 3_600 -> units.ago((seconds / 60).toInt(), ChronoUnit.MINUTES)
            seconds < 86_400 -> units.ago((seconds / 3_600).toInt(), ChronoUnit.HOURS)
            else -> units.ago((seconds / 86_400).toInt(), ChronoUnit.DAYS)
        }
    }
    return when {
        seconds < 60 -> strings.plural(R.plurals.seconds_ago, seconds.toInt(), seconds.toInt())
        seconds < 3_600 -> (seconds / 60).toInt().let { strings.plural(R.plurals.minutes_ago, it, it) }
        seconds < 86_400 -> (seconds / 3_600).toInt().let { strings.plural(R.plurals.hours_ago, it, it) }
        else -> (seconds / 86_400).toInt().let { strings.plural(R.plurals.days_ago, it, it) }
    }
}

/**
 * What to tell a rider when something fails: the core's message, written
 * for riders (in English, for now). A core exception's own `message` lists
 * its fields instead.
 */
fun riderMessage(error: Throwable, strings: Strings): String =
    if (error is PocketException) coreRiderMessage(error) else strings.get(R.string.error_generic)

/** Why real-time is unavailable, as the core tells riders (in English, for now). */
fun realtimeProblem(reason: RealtimeProblem): String = realtimeProblemMessage(reason)
