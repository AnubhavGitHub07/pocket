package org.onebusaway.pocket.ui

import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Map
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.automirrored.filled.AltRoute
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import org.onebusaway.pocket.R
import org.onebusaway.pocket.ui.theme.pocketColors

/** "Want more?": what a full OneBusAway adds, and where to get it. */
@Composable
fun WantMoreScreen(isSeattle: Boolean, onDismiss: () -> Unit) {
    val context = LocalContext.current
    FullScreenDialog(onDismiss) {
        ScrollingScreen(
            modifier = Modifier.safeDrawingPadding(),
            content = {
                Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 40.dp)) {
                    Text(
                        stringResource(R.string.want_more_title),
                        style = MaterialTheme.typography.headlineMedium.copy(fontWeight = FontWeight.Bold),
                        modifier = Modifier.semantics { heading() },
                    )
                    Text(
                        stringResource(R.string.want_more_body),
                        color = pocketColors.secondaryText,
                        modifier = Modifier.padding(top = 8.dp, bottom = 24.dp),
                    )
                    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        Feature(Icons.Default.Map, R.string.want_more_maps_name, R.string.want_more_maps)
                        Feature(Icons.AutoMirrored.Filled.AltRoute, R.string.want_more_planning_name, R.string.want_more_planning)
                        Feature(Icons.Default.Notifications, R.string.want_more_alerts_name, R.string.want_more_alerts)
                    }
                }
            },
            actions = {
                Column(
                    Modifier.padding(start = 24.dp, end = 24.dp, bottom = 12.dp, top = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (isSeattle) {
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .padding(bottom = 8.dp)
                                .background(MaterialTheme.colorScheme.primaryContainer, RoundedCornerShape(14.dp))
                                .padding(horizontal = 16.dp, vertical = 14.dp)
                                .semantics(mergeDescendants = true) {},
                        ) {
                            Text(
                                stringResource(R.string.want_more_seattle),
                                style = MaterialTheme.typography.titleSmall,
                                color = MaterialTheme.colorScheme.onPrimaryContainer,
                            )
                            Text(
                                stringResource(R.string.want_more_seattle_detail),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onPrimaryContainer,
                            )
                        }
                    }
                    PrimaryButton(onClick = { context.openLink(Links.ONEBUSAWAY) }) {
                        Text(stringResource(R.string.get_oba))
                    }
                    TextButton(onClick = onDismiss, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                        Text(stringResource(R.string.keep_using))
                    }
                }
            },
        )
    }
}

@Composable
private fun Feature(icon: ImageVector, name: Int, description: Int) {
    Row(horizontalArrangement = Arrangement.spacedBy(14.dp), modifier = Modifier.semantics(mergeDescendants = true) {}) {
        Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(stringResource(name)) }
                append(" ")
                append(stringResource(description))
            },
        )
    }
}

/** A screen over everything else, in a window of its own (so TalkBack stays in it). */
@Composable
fun FullScreenDialog(onDismiss: () -> Unit, content: @Composable () -> Unit) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        // Test tags as resource ids, so UI Automator (and scripted screenshots) can find things.
        Surface(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }, color = MaterialTheme.colorScheme.background) { content() }
    }
}
