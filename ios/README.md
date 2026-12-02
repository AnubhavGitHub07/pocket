# OneBusAway Pocket for iPhone

- `OBAPocket/`: the iPhone app (SwiftUI and MapKit), target "OBA Pocket".
- `OBAPocketTests/`, `OBAPocketUITests/`: its unit tests (Swift Testing) and
  a UI walkthrough (XCTest).
- `OBAPocketCore/`: a local Swift package wrapping the Rust core
  (`crates/oba-pocket-ffi`): setup, the stop map, search, and arrivals. The
  app depends on it by path and does `import OBAPocketCore`.
- `project.yml`: the Xcode project, as an [XcodeGen](https://github.com/yonaskolb/XcodeGen)
  spec. The generated `OBAPocket.xcodeproj` is gitignored.

## Building

On a Mac with Xcode 26 or later and XcodeGen (`brew install xcodegen`):

```sh
mise run ios-xcframework   # build the package (the Rust core and its bindings)
mise run ios-project       # generate OBAPocket.xcodeproj
open ios/OBAPocket.xcodeproj
mise run ios-test          # the package's Swift smoke tests, on the Mac
mise run ios-app-test      # the app's unit and UI tests, on an iOS simulator
```

`ios-app-test` builds the package and the project first, then runs
`xcodebuild test` on the "iPhone 18 Pro" simulator; set `IOS_SIMULATOR` to
use another.

Why the project file isn't committed: the package's binary parts aren't
either, so a checkout already needs a generate step, and `project.yml` is
short, reviewable, and never conflicts. Run `mise run ios-project` again
after adding or removing files.

`ios-xcframework` (`scripts/build-xcframework.sh`) installs the Rust targets
it needs with `rustup`, then writes:

- `OBAPocketCore/OBAPocketCoreFFI.xcframework`: `liboba_pocket_ffi.a` for
  iPhone (`ios-arm64`), the simulator on Apple silicon
  (`ios-arm64-simulator`), and the Mac (`macos-arm64`, for `swift test`),
  with its C header.
- `OBAPocketCore/Sources/OBAPocketCore/Generated/OBAPocketCore.swift`: the
  Swift bindings, from UniFFI.

Both are gitignored. Run the task again after changing the Rust code.

## The app

The app opens on Welcome until an agency is set up, then on the stop map.

- `Models/AppModel.swift`: which screen is showing (Welcome, Your Agency's
  Feeds, Building your map, the map), Settings, and Change Agency.
- `Models/SetupModel.swift`: "Building your map", turning setup's progress
  into three steps. Settings' Update Now reuses it.
- `Models/MapModel.swift`: the map's stops (loaded for the viewport once it
  rests), search, the selected stop, and My Stops.
- `Models/ArrivalsModel.swift`: All Arrivals and its route filter.
- `Models/ArrivalRow.swift`: an arrival as a rider reads it: "9:01 PM · 3 min
  late", "now", route colours, and its VoiceOver label.
- `Services/PocketService.swift`: everything the models ask of the core, as
  a protocol. `LivePocketService` runs `Pocket`'s blocking calls off the main
  actor; the tests use a fake.
- `Services/SavedStops.swift`: My Stops, as ordered stop IDs in
  `UserDefaults`.
- `Services/StorageLocation.swift`: where both live. `Pocket` gets
  `Application Support/Pocket`, and saved stops the standard defaults; the
  widget will need both in an App Group container, which is a change to this
  one file.

Launch with `-demo` for made-up downtown Seattle stops and buses, with no
network (the UI test does this).

### Languages and accessibility

The app speaks OneBusAway's 24 languages besides English: Amharic, Arabic,
Chinese (Simplified and Traditional), Farsi, French, Haitian Creole, Hindi,
Japanese, Khmer, Korean, Lao, Oromo, Polish, Portuguese, Punjabi, Russian,
Samoan, Somali, Spanish, Tagalog (`fil`), Tigrinya, Ukrainian and
Vietnamese. Every string a rider sees or hears, VoiceOver's included, is in
`OBAPocket/Support/Localizable.xcstrings` (and `InfoPlist.xcstrings` for the
app's name and location prompt), with a comment for translators. The
translations are machine-made and marked "needs review": have a native
speaker check a language before relying on it.

After adding or changing a string, run `mise run ios-strings` to put it in
the catalog, then translate it. `LocalizationTests` fails while any language
is missing a string or has the wrong placeholders. The product name stays
"OneBusAway Pocket" or "OBA Pocket" in every language.

The core's errors reach Swift as English text; `RiderProblem` (in
`OBAPocketCore`) recognises each one so the app can say it in the rider's
language.

`WalkthroughUITests` runs Apple's accessibility audit on every screen in
English, in Arabic (right to left) and at the largest text size; the few
issues it skips are false positives, each explained there.
`ScreenshotUITests` saves screenshots of each screen for checking layouts by
eye; see the comment at its top.

## Using the package

Add `ios/OBAPocketCore` to an Xcode project as a local package and link the
`OBAPocketCore` product. Then:

```swift
import OBAPocketCore

let pocket = try Pocket(dataDir: dataDirectory.path())
if !pocket.isSetUp() {
    _ = try pocket.setup(config: seattlePreset(), listener: progress)
}
let board = try pocket.arrivals(stopId: "431", nowUnix: Int64(Date.now.timeIntervalSince1970), windowMinutes: 35)
```

Every `Pocket` method blocks on disk or network: call it off the main actor
(for example from a detached `Task`). `Pocket` is thread-safe; keep one per
data directory. `setup` reports progress on the thread running it, and
`cancelSetup()` stops it from any thread.

Give `Pocket` a directory of its own (`reset()` empties it), such as one in
Application Support, or in an App Group container so the widget can read it.
`PocketError` conforms to `LocalizedError`; its `message` is written for
riders.
