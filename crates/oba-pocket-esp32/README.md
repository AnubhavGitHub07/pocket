# oba-pocket-esp32

OneBusAway Pocket on an ESP32: arrivals for your stops, printed to the serial
port every 30 seconds, straight from the agency's GTFS-RT feeds. This is
milestone 2 of the [ESP32 design doc](../../docs/esp32-arrivals-design.md):
SD card, Wi-Fi, SNTP, index load, and real-time polling. A display comes next.

It runs on ESP-IDF (std) and builds with Espressif's Xtensa Rust fork, so it
sits outside the Cargo workspace.

## Hardware

Tested on a classic ESP32 (ESP32-D0WD-V3, 4 MB flash, no PSRAM) with a
built-in microSD slot wired for SDMMC slot 1 (CMD 15, CLK 14, D0 2), used in
1-bit mode. The `sdprobe` binary finds the wiring on other boards: it tries
the common SDMMC and SPI pin sets and reports which one mounts a card.

## Setup

```sh
cargo install espup ldproxy espflash
espup install --targets esp32     # Xtensa Rust toolchain + ~/export-esp.sh
```

`mise.toml` here selects the `esp` toolchain and sources `~/export-esp.sh`,
overriding the workspace's pinned stable Rust. The first build downloads and
compiles ESP-IDF v5.5.5, which takes several minutes.

1. Build the schedule index from the repo's `pocket.toml` (your feed and
   stops): `mise run index`. This writes `index.obax`, which is compiled in.
2. `cp cfg.example.toml cfg.toml` and fill in your Wi-Fi. `cfg.toml` is
   compiled in and git-ignored.
3. `mise run flash` builds, flashes, and opens the serial monitor.

On first boot (and after reflashing with a newer index), the device installs
the index on the SD card at `/sdcard/pocket/index.obax`, then loads it from
there, decoding as it reads. Building the index on the device from the GTFS
zip is milestone 4.

## Memory

Measured on the board above with King County Metro and two downtown stops
(1,384 trips):

| Stage | Free heap |
|---|---|
| Boot | 249 KB |
| Index loaded (116 KB) | 99 KB |
| SD card unmounted | 125 KB |
| Wi-Fi up | 91 KB |
| During a poll (HTTPS download and decode) | 22–24 KB at the lowest |
| After a poll | 61 KB |

A poll of both feeds takes about 22 seconds at rush hour, mostly downloading
the 1.15 MB TripUpdates feed.

Without PSRAM there isn't room to hold the last poll's data through the next
download, so carry-forward (predicting a trip for a few minutes after it drops
out of the feed) is off, and such trips show their schedule. It turns on by
itself when PSRAM is present.

`scripts/serial-log.py` resets the board and prints its log without an
interactive terminal.
