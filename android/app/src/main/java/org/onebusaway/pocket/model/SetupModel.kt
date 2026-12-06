package org.onebusaway.pocket.model

import java.net.URI
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.onebusaway.pocket.R
import org.onebusaway.pocket.core.FeedConfig
import org.onebusaway.pocket.core.PocketException
import org.onebusaway.pocket.core.RealtimeStatus
import org.onebusaway.pocket.core.SetupProgress
import org.onebusaway.pocket.service.AppVisibility
import org.onebusaway.pocket.service.PocketService

/**
 * "Building your map": downloads the schedule, builds the stop map, and
 * checks real-time, as three steps with progress.
 */
class SetupModel(
    val config: FeedConfig,
    private val service: PocketService,
    private val strings: Strings,
    private val formats: RiderFormats,
    private val visibility: AppVisibility = AppVisibility.AlwaysForeground,
) {
    sealed interface StepState {
        data object Waiting : StepState

        /** [fraction] is null when progress can't be measured. */
        data class Active(val detail: String, val fraction: Double?) : StepState

        data class Done(val detail: String) : StepState

        /** Finished, but the real-time feed couldn't be used. */
        data class Unavailable(val detail: String) : StepState

        /** Not needed: the agency has no real-time link. */
        data class Skipped(val detail: String) : StepState
    }

    /** In order: the step's index in [State.steps]. */
    enum class StepKind { Download, Build, Realtime }

    data class Step(val kind: StepKind, val title: String, val state: StepState = StepState.Waiting) {
        val isActive: Boolean get() = state is StepState.Active
    }

    sealed interface Phase {
        data object Running : Phase

        data object Finished : Phase

        data class Failed(val message: String) : Phase

        data object Canceled : Phase
    }

    data class State(
        val steps: List<Step>,
        val phase: Phase = Phase.Running,
        /** Canceled too late: the core had already built the map and finished. */
        val finishedDespiteCancel: Boolean = false,
    ) {
        /**
         * Once the map is built, the core finishes setup even if canceled,
         * so Cancel is only offered before then.
         */
        val canCancel: Boolean
            get() = phase == Phase.Running && steps[StepKind.Build.ordinal].state !is StepState.Done
    }

    private val _state = MutableStateFlow(State(freshSteps()))
    val state: StateFlow<State> = _state.asStateFlow()

    val phase: Phase get() = _state.value.phase

    private var downloadedBytes: ULong? = null

    /** [run] is under way (a double tap on Try Again). */
    private var isRunning = false

    /** "King County Metro · Seattle" for the preset, else the feed's host. */
    val kicker: String
        get() = if (config == service.seattlePreset()) {
            strings.get(R.string.seattle_kicker)
        } else {
            runCatching { URI(config.staticUrl).host }.getOrNull() ?: config.staticUrl
        }

    /**
     * Runs setup (again, after a failure) until it finishes, fails, or is
     * canceled. If Android breaks the download while the app is in the
     * background, waits for the rider to come back and starts again rather
     * than calling that a failure.
     */
    suspend fun run() {
        // Canceled before it began, or already running.
        if (phase == Phase.Canceled || isRunning) return
        isRunning = true
        try {
            var retries = RETRIES_AFTER_BACKGROUND
            while (true) {
                val backgroundsBefore = visibility.backgroundCount
                val failure = attempt() ?: return
                if (phase != Phase.Running) return
                // The connection may have broken only because the app left
                // the screen. Any other failure (a 404, a bad zip) is the feed's.
                val backgrounded = visibility.backgroundCount != backgroundsBefore || !visibility.isForeground
                if (backgrounded && retries > 0 && failure is PocketException.Offline) {
                    retries -= 1
                    visibility.awaitForeground()
                    if (phase != Phase.Running) return
                    continue
                }
                _state.update { it.copy(phase = Phase.Failed(riderMessage(failure, strings))) }
                return
            }
        } finally {
            isRunning = false
        }
    }

    /** One try at setup: finishes it, or returns why it failed. */
    private suspend fun attempt(): Throwable? = coroutineScope {
        downloadedBytes = null
        _state.update { it.copy(steps = freshSteps(), phase = Phase.Running) }
        // Reports arrive on the setup thread; the channel keeps their order
        // and brings them to this coroutine's thread.
        val reports = Channel<SetupProgress>(Channel.UNLIMITED)
        val applying = launch { for (progress in reports) apply(progress) }
        val failure = try {
            service.setup(config) { reports.trySend(it) }
            null
        } catch (e: CancellationException) {
            reports.close()
            throw e
        } catch (e: Exception) {
            e
        }
        reports.close()
        applying.join()
        if (failure != null) return@coroutineScope failure
        when (phase) {
            Phase.Running -> _state.update { it.copy(phase = Phase.Finished) }
            Phase.Canceled -> _state.update { it.copy(finishedDespiteCancel = true) }
            else -> {}
        }
        null
    }

    /** Stops setup; the previous agency (if any) stays as it was. */
    fun cancel() {
        if (!_state.value.canCancel) return
        _state.update { it.copy(phase = Phase.Canceled) }
        service.cancelSetup()
    }

    /** One line for the step under way: "Downloading the schedule · 4.2 MB of 10.8 MB", "Building the stop map · 40%". */
    val statusLine: String
        get() {
            for (step in _state.value.steps) {
                val active = step.state as? StepState.Active ?: continue
                if (step.kind == StepKind.Build && active.fraction != null) {
                    return strings.get(R.string.setup_status_line, step.title, formats.percent(active.fraction))
                }
                return strings.get(R.string.setup_status_line, step.title, active.detail)
            }
            return strings.get(R.string.setup_starting)
        }

    fun apply(progress: SetupProgress) {
        when (progress) {
            is SetupProgress.Downloading -> {
                downloadedBytes = progress.bytes
                val sofar = size(progress.bytes)
                val total = progress.totalBytes
                if (total != null && total > 0u) {
                    set(
                        StepKind.Download,
                        StepState.Active(
                            strings.get(R.string.setup_download_progress, sofar, size(total)),
                            minOf(1.0, progress.bytes.toDouble() / total.toDouble()),
                        ),
                    )
                } else {
                    set(StepKind.Download, StepState.Active(sofar, null))
                }
            }
            is SetupProgress.Building -> {
                finishDownload()
                set(StepKind.Build, StepState.Active(strings.get(R.string.setup_building_detail), progress.fraction))
            }
            is SetupProgress.Built -> {
                finishDownload()
                val stops = progress.stops.toLong()
                set(
                    StepKind.Build,
                    StepState.Done(strings.plural(R.plurals.setup_stops, stops.toInt(), formats.number(stops))),
                )
            }
            SetupProgress.CheckingRealtime ->
                set(StepKind.Realtime, StepState.Active(strings.get(R.string.setup_realtime_checking), null))
            is SetupProgress.RealtimeChecked -> set(
                StepKind.Realtime,
                when (val status = progress.status) {
                    RealtimeStatus.Available -> StepState.Done(strings.get(R.string.setup_realtime_available))
                    is RealtimeStatus.Unavailable -> StepState.Unavailable(realtimeProblem(status.reason))
                    RealtimeStatus.NotConfigured -> StepState.Skipped(strings.get(R.string.setup_realtime_none))
                },
            )
        }
    }

    private fun size(bytes: ULong) = fileSize(bytes.toLong(), strings, formats)

    private fun finishDownload() {
        if (_state.value.steps[StepKind.Download.ordinal].state is StepState.Done) return
        val detail = downloadedBytes?.let { strings.get(R.string.setup_downloaded_size, size(it)) }
            ?: strings.get(R.string.setup_downloaded)
        set(StepKind.Download, StepState.Done(detail))
    }

    private fun set(kind: StepKind, state: StepState) {
        _state.update { current ->
            current.copy(steps = current.steps.map { if (it.kind == kind) it.copy(state = state) else it })
        }
    }

    private fun freshSteps(): List<Step> = listOf(
        Step(StepKind.Download, strings.get(R.string.setup_step_download)),
        Step(StepKind.Build, strings.get(R.string.setup_step_build)),
        Step(StepKind.Realtime, strings.get(R.string.setup_step_realtime)),
    )

    companion object {
        /** Times setup starts again, unasked, after failing while the app was in the background. */
        const val RETRIES_AFTER_BACKGROUND = 2
    }
}
