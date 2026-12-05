package org.onebusaway.pocket.ui.map

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asAndroidPath
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import org.maplibre.android.MapLibre
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.geometry.LatLngBounds
import org.maplibre.android.location.LocationComponentActivationOptions
import org.maplibre.android.location.modes.CameraMode
import org.maplibre.android.location.modes.RenderMode
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.layers.SymbolLayer
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point
import org.onebusaway.pocket.R
import org.onebusaway.pocket.core.MapRegion
import org.onebusaway.pocket.core.StopSummary
import org.onebusaway.pocket.model.MapFocus
import org.onebusaway.pocket.model.stopMeta
import org.onebusaway.pocket.model.ResourceStrings
import org.onebusaway.pocket.service.Bounds
import org.onebusaway.pocket.ui.busGlyph
import org.onebusaway.pocket.ui.theme.DarkPocketColors
import org.onebusaway.pocket.ui.theme.LightPocketColors

/** OpenFreeMap's free "Liberty" style: OpenStreetMap data, no key needed. */
const val MAP_STYLE = "https://tiles.openfreemap.org/styles/liberty"

/** OpenFreeMap's "Dark" style, for dark mode: the same data and labels. */
const val MAP_STYLE_DARK = "https://tiles.openfreemap.org/styles/dark"

private const val SOURCE = "stops"
private const val LAYER = "stops"

/** Where the map should go: a search result, or the rider's location. */
data class CameraTarget(val latitude: Double, val longitude: Double, val zoom: Double, val request: Int)

/**
 * The stop map: MapLibre with OpenFreeMap's tiles, and a pin per stop.
 * Pins are drawn by MapLibre, so each also gets an invisible TalkBack node
 * at its place on the screen (it takes no touches; taps reach the map).
 */
@Composable
fun StopMap(
    initialRegion: MapRegion?,
    pins: List<StopSummary>,
    savedIds: List<String>,
    selectedId: String?,
    focus: MapFocus?,
    target: CameraTarget?,
    showsUserLocation: Boolean,
    /** Dark mode: OpenFreeMap's dark style, switched as the theme changes. */
    dark: Boolean,
    /** Room the search bar and the panel under the map take: the camera centres in what's left. */
    topPaddingPx: Int,
    bottomPaddingPx: Int,
    /** Where the map rests: all of it, and the part not under the search bar or panel. */
    onViewportChanged: (Bounds, Bounds) -> Unit,
    onSelect: (StopSummary) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val mapView = remember {
        MapLibre.getInstance(context)
        MapView(context).apply { onCreate(null) }
    }
    var map by remember { mutableStateOf<MapLibreMap?>(null) }
    var style by remember { mutableStateOf<Style?>(null) }
    var positioned by remember { mutableStateOf(false) }
    /**
     * Where the camera last rested (latitude, longitude, zoom), kept when
     * the activity is remade (a rotation, dark mode), so the map doesn't
     * jump back to the whole agency.
     */
    var savedCamera by rememberSaveable { mutableStateOf<DoubleArray?>(null) }
    /** Each pin's place on the screen, for TalkBack; empty while the map moves. */
    var pinPlaces by remember { mutableStateOf<List<Pair<StopSummary, Offset>>>(emptyList()) }
    val currentPins by rememberUpdatedState(pins)
    val viewportChanged by rememberUpdatedState(onViewportChanged)
    val select by rememberUpdatedState(onSelect)
    val topPadding by rememberUpdatedState(topPaddingPx)
    val bottomPadding by rememberUpdatedState(bottomPaddingPx)

    fun placePins(m: MapLibreMap) {
        val width = mapView.width.toFloat()
        val height = mapView.height.toFloat()
        pinPlaces = currentPins.mapNotNull { stop ->
            val p = m.projection.toScreenLocation(LatLng(stop.lat, stop.lon))
            if (p.x in 0f..width && p.y in topPadding.toFloat()..(height - bottomPadding)) stop to Offset(p.x, p.y) else null
        }
    }

    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_START -> mapView.onStart()
                Lifecycle.Event.ON_RESUME -> mapView.onResume()
                Lifecycle.Event.ON_PAUSE -> mapView.onPause()
                Lifecycle.Event.ON_STOP -> mapView.onStop()
                else -> {}
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            mapView.onStop()
            mapView.onDestroy()
        }
    }

    LaunchedEffect(mapView) {
        mapView.getMapAsync { m ->
            m.uiSettings.apply {
                // The credit is shown above the panel, where it can be seen.
                isAttributionEnabled = false
                isLogoEnabled = false
                isRotateGesturesEnabled = false
                isTiltGesturesEnabled = false
                isCompassEnabled = false
            }
            m.addOnCameraMoveStartedListener { pinPlaces = emptyList() }
            m.addOnCameraIdleListener {
                m.cameraPosition.target?.let { savedCamera = doubleArrayOf(it.latitude, it.longitude, m.cameraPosition.zoom) }
                val box = m.projection.visibleRegion.latLngBounds
                // The part not under the search bar or panel: where the map is placed back to.
                val shown = m.projection.getVisibleRegion(false).latLngBounds
                viewportChanged(
                    Bounds(box.latitudeSouth, box.latitudeNorth, box.longitudeWest, box.longitudeEast),
                    Bounds(shown.latitudeSouth, shown.latitudeNorth, shown.longitudeWest, shown.longitudeEast),
                )
                placePins(m)
            }
            m.addOnMapClickListener { point ->
                val p = m.projection.toScreenLocation(point)
                // A 48dp target around the tap.
                val r = with(density) { 24.dp.toPx() }
                val hit = m.queryRenderedFeatures(RectF(p.x - r, p.y - r, p.x + r, p.y + r), LAYER)
                    .minByOrNull {
                        val c = it.geometry() as? Point ?: return@minByOrNull Float.MAX_VALUE
                        val s = m.projection.toScreenLocation(LatLng(c.latitude(), c.longitude()))
                        (s.x - p.x) * (s.x - p.x) + (s.y - p.y) * (s.y - p.y)
                    }
                val stop = hit?.getStringProperty("id")?.let { id -> currentPins.firstOrNull { it.id == id } }
                stop?.let(select)
                stop != null
            }
            savedCamera?.let { c ->
                positioned = true
                m.moveCamera(CameraUpdateFactory.newLatLngZoom(LatLng(c[0], c[1]), c[2]))
            }
            map = m
        }
    }

    // The style, and the pins' images and layer on it: again each time the theme changes.
    LaunchedEffect(map, dark) {
        val m = map ?: return@LaunchedEffect
        style = null
        m.setStyle(Style.Builder().fromUri(if (dark) MAP_STYLE_DARK else MAP_STYLE)) { loaded ->
            addPinImages(context, loaded, dark)
            loaded.addSource(GeoJsonSource(SOURCE))
            loaded.addLayer(
                SymbolLayer(LAYER, SOURCE).withProperties(
                    PropertyFactory.iconImage(Expression.get("kind")),
                    PropertyFactory.iconAllowOverlap(true),
                    PropertyFactory.iconIgnorePlacement(true),
                    PropertyFactory.symbolSortKey(Expression.get("order")),
                ),
            )
            style = loaded
        }
    }

    // The pins.
    LaunchedEffect(style, pins, savedIds, selectedId) {
        val source = style?.getSourceAs<GeoJsonSource>(SOURCE) ?: return@LaunchedEffect
        val features = pins.map { stop ->
            Feature.fromGeometry(Point.fromLngLat(stop.lon, stop.lat)).apply {
                addStringProperty("id", stop.id)
                val kind = when {
                    stop.id == selectedId -> "pin-selected"
                    stop.id in savedIds -> "pin-saved"
                    else -> "pin"
                }
                addStringProperty("kind", kind)
                addNumberProperty("order", if (kind == "pin-selected") 2 else if (kind == "pin-saved") 1 else 0)
            }
        }
        source.setGeoJson(FeatureCollection.fromFeatures(features))
        map?.let { placePins(it) }
    }

    // Where the map starts: where it was left, or the agency's region.
    LaunchedEffect(map, initialRegion) {
        val m = map ?: return@LaunchedEffect
        val region = initialRegion ?: return@LaunchedEffect
        if (positioned) return@LaunchedEffect
        positioned = true
        val bounds = LatLngBounds.from(
            region.centerLat + region.latSpan / 2, region.centerLon + region.lonSpan / 2,
            region.centerLat - region.latSpan / 2, region.centerLon - region.lonSpan / 2,
        )
        m.moveCamera(CameraUpdateFactory.newLatLngBounds(bounds, 0))
    }

    LaunchedEffect(map, topPaddingPx, bottomPaddingPx) {
        val m = map ?: return@LaunchedEffect
        m.setPadding(0, topPaddingPx, 0, bottomPaddingPx)
        placePins(m)
    }

    LaunchedEffect(map, focus?.request) {
        val m = map ?: return@LaunchedEffect
        val f = focus ?: return@LaunchedEffect
        positioned = true
        m.animateCamera(CameraUpdateFactory.newLatLngZoom(LatLng(f.latitude, f.longitude), maxOf(16.0, m.cameraPosition.zoom)))
    }

    LaunchedEffect(map, target?.request) {
        val m = map ?: return@LaunchedEffect
        val t = target ?: return@LaunchedEffect
        positioned = true
        m.animateCamera(CameraUpdateFactory.newLatLngZoom(LatLng(t.latitude, t.longitude), t.zoom))
    }

    LaunchedEffect(map, style, showsUserLocation) {
        val m = map ?: return@LaunchedEffect
        val s = style ?: return@LaunchedEffect
        if (showsUserLocation) enableUserLocation(context, m, s)
    }

    Box(modifier) {
        AndroidView(factory = { mapView })
        val strings = remember { ResourceStrings(context) }
        val action = stringResource(R.string.stop_pin_action)
        val half = with(density) { 24.dp.toPx() }
        for ((stop, place) in pinPlaces) {
            val meta = stopMeta(stop, strings)
            val saved = stop.id in savedIds
            val value = if (saved) stringResource(R.string.stop_pin_saved, meta) else meta
            Box(
                Modifier
                    .offset { IntOffset((place.x - half).toInt(), (place.y - half).toInt()) }
                    .size(48.dp)
                    .semantics {
                        contentDescription = "${stop.name}, $value"
                        selected = stop.id == selectedId
                        testTag = "stop-${stop.id}"
                        onClick(label = action) {
                            select(stop)
                            true
                        }
                    },
            )
        }
    }
}

@SuppressLint("MissingPermission")
private fun enableUserLocation(context: Context, map: MapLibreMap, style: Style) {
    runCatching {
        map.locationComponent.apply {
            // Each new style (light or dark) needs the component again.
            activateLocationComponent(LocationComponentActivationOptions.builder(context, style).build())
            isLocationComponentEnabled = true
            cameraMode = CameraMode.NONE
            renderMode = RenderMode.NORMAL
        }
    }
}

/**
 * A stop on the map: outlined, or filled green when saved or selected
 * (bigger, with a ring). On the dark map the green is brighter and the
 * selected pin's ring is white on a dark disc's edge, so pins stand out.
 */
private fun addPinImages(context: Context, style: Style, dark: Boolean) {
    val green = (if (dark) DarkPocketColors else LightPocketColors).pin.toArgb()
    val white = android.graphics.Color.WHITE
    style.addImage("pin", pinBitmap(context, 28f, fill = white, ring = green, ringWidth = 2f, glyph = green, glyphWidth = 1.8f))
    style.addImage("pin-saved", pinBitmap(context, 28f, fill = green, ring = green, ringWidth = 2f, glyph = white, glyphWidth = 1.8f))
    style.addImage("pin-selected", pinBitmap(context, 40f, fill = green, ring = white, ringWidth = 3f, glyph = white, glyphWidth = 2.2f))
}

private fun pinBitmap(context: Context, sizeDp: Float, fill: Int, ring: Int, ringWidth: Float, glyph: Int, glyphWidth: Float): Bitmap {
    val d = context.resources.displayMetrics.density
    val shadow = 2f * d
    val size = sizeDp * d
    val bitmap = Bitmap.createBitmap((size + shadow * 2).toInt(), (size + shadow * 2).toInt(), Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val c = size / 2 + shadow
    val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    paint.color = 0x4D000000
    canvas.drawCircle(c, c + d, size / 2, paint)
    paint.color = fill
    canvas.drawCircle(c, c, size / 2, paint)
    paint.style = Paint.Style.STROKE
    paint.strokeWidth = ringWidth * d
    paint.color = ring
    canvas.drawCircle(c, c, size / 2 - ringWidth * d / 2, paint)
    val glyphSize = size * 0.5f
    val (body, lights) = busGlyph(glyphSize)
    canvas.save()
    canvas.translate(c - glyphSize / 2, c - glyphSize / 2)
    paint.color = glyph
    paint.strokeWidth = glyphWidth * d
    paint.strokeCap = Paint.Cap.ROUND
    paint.strokeJoin = Paint.Join.ROUND
    canvas.drawPath(body.asAndroidPath(), paint)
    paint.style = Paint.Style.FILL
    canvas.drawPath(lights.asAndroidPath(), paint)
    canvas.restore()
    return bitmap
}
