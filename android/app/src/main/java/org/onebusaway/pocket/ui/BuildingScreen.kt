package org.onebusaway.pocket.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Error
import androidx.compose.material.icons.filled.RemoveCircle
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.onebusaway.pocket.R
import org.onebusaway.pocket.model.AppModel
import org.onebusaway.pocket.model.SetupModel
import org.onebusaway.pocket.model.SetupModel.Phase
import org.onebusaway.pocket.model.SetupModel.StepState
import org.onebusaway.pocket.ui.theme.pocketColors

/** "Building your map": setup's three steps, with progress. */
@Composable
fun BuildingScreen(app: AppModel, setup: SetupModel) {
    val state by setup.state.collectAsStateWithLifecycle()
    val running = state.phase == Phase.Running
    // Back cancels, while Cancel is offered; once the map is built, setup finishes anyway.
    BackHandler(enabled = state.canCancel || state.phase is Phase.Failed, onBack = app::cancelSetup)
    BackHandler(enabled = running && !state.canCancel) {}

    // The screen stays on while the map builds: Android may cut off a
    // download once the phone sleeps.
    val view = LocalView.current
    DisposableEffect(running) {
        view.keepScreenOn = running
        onDispose { view.keepScreenOn = false }
    }

    ScrollingScreen(
        modifier = Modifier.safeDrawingPadding(),
        content = {
            Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 48.dp)) {
                Text(setup.kicker, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
                Text(
                    stringResource(R.string.building_title),
                    style = MaterialTheme.typography.headlineMedium.copy(fontWeight = FontWeight.Bold),
                    modifier = Modifier.padding(top = 4.dp).semantics { heading() },
                )
                Text(
                    stringResource(R.string.building_body),
                    style = MaterialTheme.typography.bodyMedium,
                    color = pocketColors.secondaryText,
                    modifier = Modifier.padding(top = 8.dp, bottom = 32.dp),
                )
                Column(verticalArrangement = Arrangement.spacedBy(22.dp)) {
                    state.steps.forEach { StepRow(it) }
                }
                val failed = state.phase as? Phase.Failed
                if (failed != null) {
                    Row(Modifier.padding(top = 28.dp)) {
                        Icon(Icons.Default.Warning, contentDescription = null, tint = pocketColors.early, modifier = Modifier.padding(end = 8.dp))
                        Text(
                            failed.message,
                            style = MaterialTheme.typography.bodyLarge,
                            color = pocketColors.early,
                            modifier = Modifier.testTag("setup-problem").semantics { liveRegion = LiveRegionMode.Assertive },
                        )
                    }
                }
                // What TalkBack says as setup goes: each step starting, then
                // the map ready (a failure is read from its own text). Not
                // every percent.
                val announcement = when (state.phase) {
                    Phase.Finished -> stringResource(R.string.setup_ready)
                    Phase.Running -> state.steps.firstOrNull { it.isActive }?.title
                    else -> null
                }
                if (announcement != null) {
                    Box(Modifier.size(1.dp).semantics { liveRegion = LiveRegionMode.Polite; contentDescription = announcement })
                }
            }
        },
        actions = {
            Column(
                Modifier.padding(start = 24.dp, end = 24.dp, bottom = 16.dp, top = 8.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                when (state.phase) {
                    // In the app's scope: showing the map takes this screen
                    // away, which would cancel a screen-scoped coroutine
                    // before the map loads.
                    Phase.Finished -> PrimaryButton(
                        onClick = { app.launch { showMap() } },
                        modifier = Modifier.testTag("show-map"),
                    ) { Text(stringResource(R.string.show_map)) }
                    is Phase.Failed -> {
                        PrimaryButton(onClick = app::retrySetup, modifier = Modifier.testTag("try-again")) {
                            Text(stringResource(R.string.try_again))
                        }
                        SecondaryButton(onClick = app::cancelSetup) { Text(stringResource(R.string.cancel)) }
                    }
                    Phase.Running, Phase.Canceled ->
                        if (state.canCancel) {
                            SecondaryButton(onClick = app::cancelSetup, modifier = Modifier.testTag("cancel-setup")) {
                                Text(stringResource(R.string.cancel))
                            }
                        }
                }
            }
        },
    )
}

@Composable
private fun StepRow(step: SetupModel.Step) {
    val detail = when (val s = step.state) {
        StepState.Waiting -> stringResource(R.string.setup_waiting)
        is StepState.Active -> s.detail
        is StepState.Done -> s.detail
        is StepState.Unavailable -> s.detail
        is StepState.Skipped -> s.detail
    }
    val spokenState = when (val s = step.state) {
        StepState.Waiting -> ""
        is StepState.Active -> s.fraction?.let { java.text.NumberFormat.getPercentInstance().format(it) } ?: stringResource(R.string.setup_in_progress)
        is StepState.Done -> stringResource(R.string.setup_finished)
        is StepState.Unavailable -> stringResource(R.string.setup_not_available)
        is StepState.Skipped -> stringResource(R.string.setup_skipped)
    }
    Row(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) { stateDescription = spokenState },
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        StepIndicator(step.state)
        Column(Modifier.weight(1f)) {
            Text(
                step.title,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = if (step.isActive) FontWeight.SemiBold else FontWeight.Normal,
                color = if (step.state == StepState.Waiting) pocketColors.secondaryText else MaterialTheme.colorScheme.onSurface,
            )
            Text(detail, style = MaterialTheme.typography.bodySmall, color = pocketColors.secondaryText)
            val active = step.state as? StepState.Active
            if (active != null) {
                val modifier = Modifier.fillMaxWidth().padding(top = 6.dp).clearAndSetSemantics {}
                val fraction = active.fraction
                if (fraction != null) {
                    LinearProgressIndicator(progress = { fraction.toFloat() }, modifier = modifier, color = pocketColors.brandFill)
                } else {
                    LinearProgressIndicator(modifier = modifier, color = pocketColors.brandFill)
                }
            }
        }
    }
}

@Composable
private fun StepIndicator(state: StepState) {
    val size = Modifier.size(28.dp).clearAndSetSemantics {}
    when (state) {
        StepState.Waiting -> Box(size.border(2.dp, MaterialTheme.colorScheme.outlineVariant, CircleShape))
        is StepState.Active -> Box(size.border(2.dp, pocketColors.brandFill, CircleShape))
        is StepState.Done -> Box(size.background(pocketColors.brandFill, CircleShape), contentAlignment = Alignment.Center) {
            Icon(Icons.Default.Check, contentDescription = null, tint = Color.White, modifier = Modifier.size(18.dp))
        }
        is StepState.Unavailable -> Icon(Icons.Default.Error, contentDescription = null, tint = pocketColors.scheduled, modifier = size)
        is StepState.Skipped -> Icon(Icons.Default.RemoveCircle, contentDescription = null, tint = pocketColors.scheduled, modifier = size)
    }
}
