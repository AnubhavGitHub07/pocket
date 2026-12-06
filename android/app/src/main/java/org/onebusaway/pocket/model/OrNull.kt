package org.onebusaway.pocket.model

import kotlinx.coroutines.CancellationException

/**
 * [block]'s result, or null if it fails. Unlike `runCatching`, it lets
 * cancellation through, so a canceled caller stops rather than carry on
 * as if the call had merely failed.
 */
internal suspend fun <T> orNull(block: suspend () -> T): T? = try {
    block()
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    null
}
