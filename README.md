# OneBusAway Pocket

A standalone version of OneBusAway that can run on ESP32 microcontrollers, mobile phones, or desktop computers without a OneBusAway server. Perfect for anyone who wants to know when their bus or train is coming, without the hassle of managing a server.

It reads an agency's public GTFS and GTFS-RT feeds directly and shows a OneBusAway-style arrivals board for the stops you care about. See [the vision](docs/oba-pocket-vision.md) and [the ESP32 design](docs/esp32-arrivals-design.md).

```text
$ oba-pocket --config pocket.toml
3rd Ave & Pike St (stop 431) · 8:52 PM
  E Line  Downtown Seattle                   8:52 PM         now  3 min early
  D Line  Downtown Seattle Uptown            8:57 PM       4 min  2 min early
  C Line  West Seattle Alaska Junction       8:57 PM       4 min  2 min late
  21      Westwood Village Via 35th Ave SW   9:07 PM      15 min  5 min late
  C Line  West Seattle Alaska Junction       9:10 PM      17 min  on time
```

## Quick start

```sh
mise install                       # Rust toolchain pinned in mise.toml
cp pocket.example.toml pocket.toml # King County Metro feeds, two downtown stops
cargo run --release -- --config pocket.toml
cargo run --release -- --watch     # refresh real-time data every 30 s
```

The static GTFS zip is cached for 24 hours (`--refresh` forces a download; `--cache-dir` moves the cache). Stop and route IDs are raw GTFS IDs: OneBusAway's `1_431` is `stop_id = "431"`.

## Layout

| Crate | What it is |
|---|---|
| [`oba-pocket-core`](crates/oba-pocket-core) | `no_std` + `alloc`. Streaming GTFS CSV reader, filtered schedule index, GTFS-RT decoder, arrivals engine. No I/O; platforms supply bytes and the time. |
| [`oba-pocket-cli`](crates/oba-pocket-cli) | The `oba-pocket` binary: config, HTTP + cache, reading GTFS from the zip, a text board. |

The core's arrivals logic follows OneBusAway's `arrivals-and-departures-for-stop`: OneBusAway's 5/35-minute window, service days anchored at noon minus 12 h (so DST works), trips past 24:00, `calendar_dates` exceptions, matching trip updates by (trip ID, start date), predictions at the stop or carried forward from an earlier stop, canceled trips, skipped stops, `NO_DATA`, and stale-prediction cutoffs. It has been checked by hand against the production Puget Sound OneBusAway server.

## Development

```sh
mise run ci     # everything CI runs: fmt, clippy -D warnings, tests, no_std build
mise run test
mise run nostd  # builds the core for thumbv7em-none-eabihf to keep it std-free
mise run deny   # cargo-deny: dependency licenses must be Apache-2.0 compatible
```

CI runs the same mise tasks in GitHub Actions on Linux and macOS. The GTFS-RT test fixture in `crates/oba-pocket-cli/tests/fixtures` is committed as a binary; `regenerate.sh` rebuilds it from the textproto (needs `protoc`).

## MVP limitations

- Stop times without times (which need interpolation) are skipped, and so are `frequencies.txt` trips.
- An update for a different stop that gives only an absolute time, with no delay, can't be carried to our stop. The index only keeps our stop's schedule.
- `ADDED`/`NEW` trips aren't in the static schedule, so they're ignored.
- No service alerts yet, and no binary index format yet. The CLI rebuilds the index from the zip on each start, which takes about 1 s for King County Metro.
- OneBusAway keeps a vehicle's last known deviation across polls. A single run only sees the current feed.

## License

Apache License 2.0, the same as the rest of OneBusAway. See [LICENSE](LICENSE).
