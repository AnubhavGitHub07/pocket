package org.onebusaway.pocket.model

import java.net.URI
import org.onebusaway.pocket.R
import org.onebusaway.pocket.core.FeedConfig
import org.onebusaway.pocket.core.Header

/** "Your Agency's Feeds": the links a rider pastes, and what's wrong with them. */
data class FeedForm(
    val staticUrl: String = "",
    val tripUpdatesUrl: String = "",
    val vehiclePositionsUrl: String = "",
    val headerName: String = "",
    val headerValue: String = "",
) {
    /** In the form's order. */
    enum class Field { StaticUrl, TripUpdatesUrl, VehiclePositionsUrl, HeaderName, HeaderValue }

    /** Each problem, by field, as a string resource. */
    val errors: Map<Field, Int>
        get() {
            val errors = mutableMapOf<Field, Int>()
            if (staticUrl.isBlank()) {
                errors[Field.StaticUrl] = R.string.feed_error_static_missing
            } else if (!isWebAddress(staticUrl)) {
                errors[Field.StaticUrl] = R.string.feed_error_not_a_link
            }
            for ((field, link) in listOf(Field.TripUpdatesUrl to tripUpdatesUrl, Field.VehiclePositionsUrl to vehiclePositionsUrl)) {
                if (link.isNotBlank() && !isWebAddress(link)) errors[field] = R.string.feed_error_not_a_link
            }
            val hasName = headerName.isNotBlank()
            val hasValue = headerValue.isNotBlank()
            if (hasName && !hasValue) errors[Field.HeaderValue] = R.string.feed_error_key_missing
            if (!hasName && hasValue) errors[Field.HeaderName] = R.string.feed_error_key_name_missing
            return errors
        }

    /** The feeds to set up, once the form has no errors. */
    val config: FeedConfig?
        get() {
            if (errors.isNotEmpty()) return null
            fun optional(link: String) = link.trim().ifEmpty { null }
            val headers = if (headerName.isBlank()) emptyList() else listOf(Header(headerName.trim(), headerValue.trim()))
            return FeedConfig(staticUrl.trim(), optional(tripUpdatesUrl), optional(vehiclePositionsUrl), headers)
        }

    private fun isWebAddress(text: String): Boolean {
        val uri = runCatching { URI(text.trim()) }.getOrNull() ?: return false
        val scheme = uri.scheme?.lowercase() ?: return false
        return (scheme == "https" || scheme == "http") && !uri.host.isNullOrEmpty()
    }
}
