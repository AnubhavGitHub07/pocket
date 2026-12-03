package org.onebusaway.pocket.service

import android.app.Activity
import android.app.Application
import android.os.Bundle
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first

/**
 * Whether the app is on screen. Setup uses it to tell a download Android
 * broke while the app was in the background (its network cut off, or the
 * process frozen) from a feed that's really down.
 */
interface AppVisibility {
    /** How many times the app has left the screen since launch. */
    val backgroundCount: Long

    val isForeground: Boolean

    /** Returns once the app is on screen. */
    suspend fun awaitForeground()

    /** Always on screen: tests and previews. */
    object AlwaysForeground : AppVisibility {
        override val backgroundCount: Long = 0
        override val isForeground: Boolean = true

        override suspend fun awaitForeground() {}
    }
}

/** Counts the app's started activities: on screen while one is. */
class ActivityVisibility(application: Application) : AppVisibility, Application.ActivityLifecycleCallbacks {
    private var started = 0
    private val foreground = MutableStateFlow(false)

    @Volatile
    override var backgroundCount: Long = 0
        private set

    override val isForeground: Boolean get() = foreground.value

    init {
        application.registerActivityLifecycleCallbacks(this)
    }

    override suspend fun awaitForeground() {
        foreground.first { it }
    }

    override fun onActivityStarted(activity: Activity) {
        started += 1
        foreground.value = true
    }

    override fun onActivityStopped(activity: Activity) {
        started -= 1
        // A configuration change stops the old activity after starting the new one.
        if (started <= 0 && !activity.isChangingConfigurations) {
            started = 0
            backgroundCount += 1
            foreground.value = false
        }
    }

    override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}

    override fun onActivityResumed(activity: Activity) {}

    override fun onActivityPaused(activity: Activity) {}

    override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}

    override fun onActivityDestroyed(activity: Activity) {}
}
