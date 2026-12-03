package org.onebusaway.pocket.model

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.onebusaway.pocket.core.FeedConfig
import org.onebusaway.pocket.core.PocketException
import org.onebusaway.pocket.core.RealtimeStatus
import org.onebusaway.pocket.core.SetupProgress
import org.onebusaway.pocket.model.SetupModel.Phase
import org.onebusaway.pocket.model.SetupModel.StepKind
import org.onebusaway.pocket.model.SetupModel.StepState

class SetupModelTest {
    private val service = FakePocketService()
    private val visibility = FakeVisibility()

    private fun model(config: FeedConfig = SEATTLE_PRESET) =
        SetupModel(config, service, XmlStrings, RiderFormats.US, visibility)

    private fun SetupModel.step(kind: StepKind) = state.value.steps[kind.ordinal].state

    // Leaving the app

    @Test fun aSetupThatFailsInTheBackgroundStartsAgainWhenTheRiderIsBack() = runTest {
        var attempts = 0
        service.setupScript = { _, _ ->
            attempts += 1
            if (attempts == 1) {
                visibility.leave()
                throw PocketException.Offline("Couldn't connect.")
            }
            FakePocketService.status()
        }
        val setup = model()
        val run = launch { setup.run() }
        runCurrent()
        // Waits for the rider rather than failing, or retrying in the background.
        assertEquals(1, attempts)
        assertEquals(Phase.Running, setup.phase)
        visibility.comeBack()
        run.join()
        assertEquals(Phase.Finished, setup.phase)
        assertEquals(2, attempts)
    }

    @Test fun aFailureOnScreenIsAFailure() = runTest {
        service.setupScript = { _, _ -> throw PocketException.Offline("Couldn't connect. Check your internet connection and try again.") }
        val setup = model()
        setup.run()
        assertEquals(1, service.setupConfigs.size)
        assertEquals(Phase.Failed("Couldn't connect. Check your internet connection and try again."), setup.phase)
        assertEquals(0, visibility.waits)
    }

    @Test fun aFeedProblemInTheBackgroundIsStillAFailure() = runTest {
        service.setupScript = { _, _ ->
            visibility.leave()
            throw PocketException.ServerException("The server answered with an error (HTTP 404). Check the link and try again.")
        }
        val setup = model()
        setup.run()
        assertEquals(1, service.setupConfigs.size)
        assertTrue(setup.phase is Phase.Failed)
    }

    @Test fun brokenInTheBackgroundOverAndOverItGivesUp() = runTest {
        service.setupScript = { _, _ ->
            visibility.leave()
            visibility.comeBack()
            throw PocketException.Offline("down")
        }
        val setup = model()
        setup.run()
        assertEquals(1 + SetupModel.RETRIES_AFTER_BACKGROUND, service.setupConfigs.size)
        assertTrue(setup.phase is Phase.Failed)
    }

    // Progress

    @Test fun startsWithEveryStepWaiting() {
        val setup = model()
        assertEquals(listOf("Downloading the schedule", "Building the stop map", "Checking real-time"), setup.state.value.steps.map { it.title })
        assertTrue(setup.state.value.steps.all { it.state == StepState.Waiting })
        assertEquals("Starting…", setup.statusLine)
    }

    @Test fun downloadingShowsMegabytesAndAFraction() {
        val setup = model()
        setup.apply(SetupProgress.Downloading(4_200_000uL, 10_800_000uL))
        val state = setup.step(StepKind.Download) as StepState.Active
        assertEquals("4.2 MB of 10.8 MB", state.detail)
        assertEquals(4.2 / 10.8, state.fraction!!, 0.0001)
        assertEquals("Downloading the schedule · 4.2 MB of 10.8 MB", setup.statusLine)
    }

    @Test fun downloadingWithoutATotalHasNoFraction() {
        val setup = model()
        setup.apply(SetupProgress.Downloading(512_000uL, null))
        assertEquals(StepState.Active("512 KB", null), setup.step(StepKind.Download))
    }

    @Test fun aDownloadStartsAtANumberNotAWord() {
        val setup = model()
        setup.apply(SetupProgress.Downloading(0uL, 10_800_000uL))
        assertEquals("0 bytes of 10.8 MB", (setup.step(StepKind.Download) as StepState.Active).detail)
    }

    @Test fun buildingFinishesTheDownload() {
        val setup = model()
        setup.apply(SetupProgress.Downloading(10_800_000uL, 10_800_000uL))
        setup.apply(SetupProgress.Building(0.4))
        assertEquals(StepState.Done("10.8 MB downloaded"), setup.step(StepKind.Download))
        assertEquals(StepState.Active("Placing stops on the map", 0.4), setup.step(StepKind.Build))
        assertEquals("Building the stop map · 40%", setup.statusLine)
    }

    @Test fun builtCountsTheStops() {
        val setup = model()
        setup.apply(SetupProgress.Built(6268uL))
        assertEquals(StepState.Done("Downloaded"), setup.step(StepKind.Download))
        assertEquals(StepState.Done("6,268 stops"), setup.step(StepKind.Build))
        setup.apply(SetupProgress.Built(1uL))
        assertEquals(StepState.Done("1 stop"), setup.step(StepKind.Build))
    }

    @Test fun realtimeStates() {
        val setup = model()
        setup.apply(SetupProgress.CheckingRealtime)
        assertEquals(StepState.Active("Contacting the trip updates feed", null), setup.step(StepKind.Realtime))
        setup.apply(SetupProgress.RealtimeChecked(RealtimeStatus.Available))
        assertEquals(StepState.Done("Live updates are coming in"), setup.step(StepKind.Realtime))
        setup.apply(SetupProgress.RealtimeChecked(RealtimeStatus.Unavailable("The real-time feed couldn't be read.")))
        assertEquals(StepState.Unavailable("The real-time feed couldn't be read."), setup.step(StepKind.Realtime))
        setup.apply(SetupProgress.RealtimeChecked(RealtimeStatus.NotConfigured))
        assertEquals(StepState.Skipped("No real-time link, so times will come from the schedule"), setup.step(StepKind.Realtime))
    }

    // Running

    @Test fun runsSetupToTheEnd() = runTest {
        val setup = model()
        setup.run()
        assertEquals(Phase.Finished, setup.phase)
        assertEquals(listOf(SEATTLE_PRESET), service.setupConfigs)
        assertTrue(setup.state.value.steps.all { it.state is StepState.Done })
    }

    @Test fun unexpectedErrorsGetAGenericMessage() = runTest {
        service.setupScript = { _, _ -> throw IllegalStateException("boom") }
        val setup = model()
        setup.run()
        assertEquals(Phase.Failed("Something went wrong. Try again."), setup.phase)
    }

    @Test fun tryAgainStartsOver() = runTest {
        var fail = true
        service.setupScript = { _, report ->
            report(SetupProgress.Downloading(1_000_000uL, 2_000_000uL))
            if (fail) throw PocketException.NotAGtfsZip("That link didn't download a GTFS schedule.")
            FakePocketService.status()
        }
        val setup = model()
        setup.run()
        assertTrue(setup.phase is Phase.Failed)
        fail = false
        setup.run()
        assertEquals(Phase.Finished, setup.phase)
        assertEquals(StepState.Waiting, setup.step(StepKind.Build))
    }

    @Test fun cancelStopsSetupAndIgnoresItsError() = runTest {
        val gate = CompletableDeferred<Unit>()
        service.setupScript = { _, report ->
            report(SetupProgress.Downloading(0uL, 100uL))
            gate.await()
            throw PocketException.Canceled("Setup was canceled.")
        }
        val setup = model()
        val run = launch { setup.run() }
        runCurrent()
        assertTrue(setup.state.value.canCancel)
        setup.cancel()
        assertEquals(1, service.cancels)
        gate.complete(Unit)
        run.join()
        assertEquals(Phase.Canceled, setup.phase)
    }

    @Test fun canceledBeforeItBeganNeverStarts() = runTest {
        val setup = model()
        setup.cancel()
        setup.run()
        assertEquals(Phase.Canceled, setup.phase)
        assertTrue(service.setupConfigs.isEmpty())
    }

    @Test fun cancelIsOnlyOfferedUntilTheMapIsBuilt() {
        val setup = model()
        assertTrue(setup.state.value.canCancel)
        setup.apply(SetupProgress.Building(0.9))
        assertTrue(setup.state.value.canCancel)
        setup.apply(SetupProgress.Built(10uL))
        assertFalse(setup.state.value.canCancel)
        setup.cancel()
        assertEquals(0, service.cancels)
    }

    @Test fun aCancelThatComesTooLateFinishesAnyway() = runTest {
        val gate = CompletableDeferred<Unit>()
        service.setupScript = { _, _ ->
            gate.await()
            FakePocketService.status()
        }
        val setup = model()
        val run = launch { setup.run() }
        runCurrent()
        setup.cancel()
        gate.complete(Unit)
        run.join()
        assertEquals(Phase.Canceled, setup.phase)
        assertTrue(setup.state.value.finishedDespiteCancel)
        advanceUntilIdle()
    }

    @Test fun kickerNamesTheAgency() {
        assertEquals("King County Metro · Seattle", model().kicker)
        assertEquals("gtfs.example.org", model(FeedConfig("https://gtfs.example.org/feed.zip", null, null, emptyList())).kicker)
    }
}
