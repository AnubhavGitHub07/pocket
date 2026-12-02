# OneBusAway Pocket for iPhone

`OBAPocketCore/` is a local Swift package wrapping the Rust core
(`crates/oba-pocket-ffi`): setup, the stop map, search, and arrivals. The
iPhone app depends on it by path and does `import OBAPocketCore`.

## Building

The package's binary parts are generated, not committed. On a Mac with Xcode:

```sh
mise run ios-xcframework   # build the package
mise run ios-test          # build it, then run its Swift smoke tests on the Mac
```

`ios-xcframework` (`scripts/build-xcframework.sh`) installs the Rust targets
it needs with `rustup`, then writes:

- `OBAPocketCore/OBAPocketCoreFFI.xcframework`: `liboba_pocket_ffi.a` for
  iPhone (`ios-arm64`), the simulator on Apple silicon
  (`ios-arm64-simulator`), and the Mac (`macos-arm64`, for `swift test`),
  with its C header.
- `OBAPocketCore/Sources/OBAPocketCore/Generated/OBAPocketCore.swift`: the
  Swift bindings, from UniFFI.

Both are gitignored. Run the task again after changing the Rust code.

## Using it

Add `ios/OBAPocketCore` to the Xcode project as a local package and link the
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
