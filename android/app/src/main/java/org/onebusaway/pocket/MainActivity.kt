package org.onebusaway.pocket

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import org.onebusaway.pocket.model.PocketLink
import org.onebusaway.pocket.ui.RootScreen
import org.onebusaway.pocket.ui.StartupProblem
import org.onebusaway.pocket.ui.theme.PocketTheme

/** The app's one activity: shows the app model's screens. */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = (application as PocketApplication).appModel(demo = intent.getBooleanExtra(EXTRA_DEMO, false))
        if (savedInstanceState == null) openLink(intent)
        // Remade for a new language (Settings > Apps > OBA Pocket > Language).
        (application as PocketApplication).noticeLanguage(resources.configuration.locales.toLanguageTags())
        setContent {
            PocketTheme {
                app.fold(
                    onSuccess = { RootScreen(it) },
                    onFailure = { StartupProblem(it.message.orEmpty()) },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        openLink(intent)
    }

    /** A widget's link: the map on its stop. */
    private fun openLink(intent: Intent?) {
        val stopId = PocketLink.stopId(intent?.dataString) ?: return
        (application as PocketApplication).appModel(demo = false).getOrNull()?.openStop(stopId)
    }

    companion object {
        /** Launch with made-up Seattle data: `adb shell am start -n org.onebusaway.pocket/.MainActivity --ez demo true`. */
        const val EXTRA_DEMO = "demo"
    }
}
