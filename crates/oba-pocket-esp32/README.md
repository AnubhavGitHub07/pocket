# oba-pocket-esp32

OneBusAway Pocket on an ESP32: arrivals for your stops, printed to the serial
port every 30 seconds, straight from the agency's GTFS-RT feeds. This is
milestone 2 of the [ESP32 design doc](../../docs/esp32-arrivals-design.md):
SD card, Wi-Fi, SNTP, index load, and real-time polling. A display comes next.

It runs on ESP-IDF (std) and builds with Espressif's Xtensa Rust fork, so it
sits outside the Cargo workspace.

## Hardware

Tested on a classic ESP32 (ESP32-D0WD-V3, 4 MB flash, 8 MB PSRAM, of which
the classic ESP32 maps 4 MB) with a built-in microSD slot wired for SDMMC
slot 1 (CMD 15, CLK 14, D0 2), used in 1-bit mode. The `sdprobe` binary finds the wiring on other boards: it tries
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

On first boot (and after reflashing with a different index), the device installs
the index on the SD card at `/sdcard/pocket/index.obax`, then loads it from
there, decoding as it reads. Building the index on the device from the GTFS
zip is milestone 4.

## Memory

PSRAM is enabled when present (`CONFIG_SPIRAM_IGNORE_NOTFOUND` lets boards
without it boot too). Measured with King County Metro and two downtown stops
(1,384 trips):

| Stage | Internal RAM only | With PSRAM |
|---|---|---|
| Boot | 249 KB | 4.3 MB |
| Index loaded | 99 KB (index: 116 KB) | 4.2 MB |
| Wi-Fi up (card unmounted) | 91 KB | 4.2 MB |
| Lowest during a poll | 22–24 KB | 4.0 MB |

A poll of both feeds takes about 22 seconds at rush hour, mostly downloading
the 1.15 MB TripUpdates feed.

On internal RAM alone there isn't room to hold the last poll's data through
the next download, so without PSRAM carry-forward (predicting a trip for a
few minutes after it drops out of the feed) is off, and such trips show their
schedule. With PSRAM it's on. The trimmed Wi-Fi and mbedTLS buffers in
`sdkconfig.defaults` are what make the internal-RAM-only case fit.

`scripts/serial-log.py` resets the board and prints its log without an
interactive terminal.
