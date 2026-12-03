package org.onebusaway.pocket.ui.map

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationManager
import android.os.CancellationSignal
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.location.LocationManagerCompat
import androidx.core.net.toUri

/**
 * Finds the rider, asking for location only when they tap the locate
 * button or "Show Stops Near Me". A rider who said no for good is sent to
 * the app's settings instead (`showsLocationOff`).
 */
class LocationPermission internal constructor(
    private val context: Context,
    private val request: () -> Unit,
) {
    var isAllowed by mutableStateOf(hasPermission(context))
        internal set

    /** The rider has turned location off for the app: offer its settings. */
    var showsLocationOff by mutableStateOf(false)

    internal var pending: ((Location) -> Unit)? = null
    internal var asked = false

    /** Finds the rider once, asking for permission first if needed, then calls [action] with where they are. */
    fun locate(action: (Location) -> Unit) {
        if (hasPermission(context)) {
            isAllowed = true
            currentLocation(context, action)
            return
        }
        val activity = context.findActivity()
        val canAsk = activity != null &&
            (!asked || ActivityCompat.shouldShowRequestPermissionRationale(activity, Manifest.permission.ACCESS_FINE_LOCATION))
        if (canAsk) {
            pending = action
            request()
        } else {
            showsLocationOff = true
        }
    }

    fun openAppSettings() {
        showsLocationOff = false
        context.startActivity(
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    internal fun onResult(granted: Boolean) {
        asked = true
        isAllowed = granted
        val action = pending
        pending = null
        if (granted && action != null) currentLocation(context, action)
    }

    companion object {
        fun hasPermission(context: Context): Boolean =
            ContextCompat.checkSelfPermission(context, Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED ||
                ContextCompat.checkSelfPermission(context, Manifest.permission.ACCESS_COARSE_LOCATION) == PackageManager.PERMISSION_GRANTED
    }
}

@Composable
fun rememberLocationPermission(): LocationPermission {
    val context = LocalContext.current
    var holder by remember { mutableStateOf<LocationPermission?>(null) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
        holder?.onResult(result.values.any { it })
    }
    return remember {
        LocationPermission(context) {
            launcher.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
        }.also { holder = it }
    }
}

/** Where the rider is: a fix from the last two minutes, or a fresh one. */
@SuppressLint("MissingPermission")
private fun currentLocation(context: Context, action: (Location) -> Unit) {
    val manager = context.getSystemService(LocationManager::class.java) ?: return
    val providers = listOf("fused", LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER)
        .filter { runCatching { manager.isProviderEnabled(it) }.getOrDefault(false) }
    val recent = providers
        .mapNotNull { runCatching { manager.getLastKnownLocation(it) }.getOrNull() }
        .filter { System.currentTimeMillis() - it.time < 120_000 }
        .maxByOrNull { it.time }
    if (recent != null) {
        action(recent)
        return
    }
    val provider = providers.firstOrNull() ?: return
    runCatching {
        LocationManagerCompat.getCurrentLocation(
            manager, provider, null as CancellationSignal?, ContextCompat.getMainExecutor(context),
        ) { location -> location?.let(action) }
    }
}

private fun Context.findActivity(): Activity? {
    var current: Context? = this
    while (current is ContextWrapper) {
        if (current is Activity) return current
        current = current.baseContext
    }
    return null
}
