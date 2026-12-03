package org.onebusaway.pocket

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import org.onebusaway.pocket.ui.RootScreen
import org.onebusaway.pocket.ui.StartupProblem
import org.onebusaway.pocket.ui.theme.PocketTheme

/** The app's one activity: shows the app model's screens. */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = (application as PocketApplication).appModel(demo = intent.getBooleanExtra(EXTRA_DEMO, false))
        setContent {
            PocketTheme {
                app.fold(
                    onSuccess = { RootScreen(it) },
                    onFailure = { StartupProblem(it.message.orEmpty()) },
                )
            }
        }
    }

    companion object {
        /** Launch with made-up Seattle data: `adb shell am start -n org.onebusaway.pocket/.MainActivity --ez demo true`. */
        const val EXTRA_DEMO = "demo"
    }
}
