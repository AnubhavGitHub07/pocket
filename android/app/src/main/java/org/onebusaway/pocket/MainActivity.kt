package org.onebusaway.pocket

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.onebusaway.pocket.core.Pocket
import org.onebusaway.pocket.core.SetupListener
import org.onebusaway.pocket.core.SetupProgress
import org.onebusaway.pocket.core.seattlePreset
import org.onebusaway.pocket.core.setHttpTransport
import org.onebusaway.pocket.net.AndroidHttpTransport

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setHttpTransport(AndroidHttpTransport())
        val dir = filesDir.resolve("Pocket").apply { mkdirs() }
        setContent {
            MaterialTheme {
                var status by remember { mutableStateOf("Starting") }
                LaunchedEffect(Unit) {
                    status = withContext(Dispatchers.IO) {
                        try {
                            val pocket = Pocket(dir.path)
                            if (!pocket.isSetUp()) {
                                pocket.setup(seattlePreset(), object : SetupListener {
                                    override fun onProgress(progress: SetupProgress) {}
                                })
                            }
                            val s = pocket.feedStatus()
                            "SMOKE OK ${s.agencyName} stops=${s.stopCount} last=${s.lastServiceDate}"
                        } catch (e: Exception) {
                            "SMOKE FAIL ${e::class.simpleName}: ${e.message}"
                        }
                    }
                    android.util.Log.i("OBAPocket", status)
                }
                Text(status, Modifier.padding(32.dp))
            }
        }
    }
}
