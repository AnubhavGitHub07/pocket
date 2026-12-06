# oba-pocket-esp32

OneBusAway Pocket on an ESP32: arrivals for your stops on a tricolor e-ink
display or a 16×2 character LCD, straight from the agency's GTFS-RT feeds. This is milestones 2 and 3
of the [ESP32 design doc](../../docs/esp32-arrivals-design.md): SD card,
Wi-Fi, SNTP, index load, real-time polling, and the display.

It runs on ESP-IDF (std) and builds with Espressif's Xtensa Rust fork, so it
sits outside the Cargo workspace.

## Hardware

Two boards are supported. Pick one with a Cargo feature:

| Feature | Board | Display | Index from |
|---|---|---|---|
| `feather-eink` (default) | Adafruit ESP32 Feather V2 | 2.13" tricolor e-ink FeatherWing | microSD card |
| `wrover-lcd` | Freenove ESP32-WROVER | 16×2 I²C character LCD ("1602 IIC") | the firmware |

### Feather V2 + e-ink FeatherWing

- [Adafruit ESP32 Feather V2](https://www.adafruit.com/product/5400)
  (ESP32-PICO-V3-02, 8 MB flash, 2 MB PSRAM)
- [Adafruit 2.13" HD tricolor eInk FeatherWing](https://www.adafruit.com/product/4814)
  (250×122, SSD1680, black/white/red), with a microSD card in its slot

The Feather plugs straight into the wing, so there's no wiring. Everything
shares the Feather's SPI bus (SCK 5, MOSI 19, MISO 21):

| Wing part | Feather pin |
|---|---|
| E-ink CS | GPIO 15 |
| E-ink DC | GPIO 33 |
| microSD CS | GPIO 14 |
| SRAM CS (unused, held high) | GPIO 32 |

The wing ties the panel's reset to the Feather's and leaves BUSY on an
unconnected pad. So the driver (`src/epd.rs`) resets the controller with a
command and waits a fixed ~15 s per refresh instead of polling BUSY. Note the
panel's RAM offset is 0, not Adafruit_EPD's 1, which draws everything 8 px
low on this panel.

### Freenove ESP32-WROVER + 16×2 LCD

The LCD module (an HD44780 behind a PCF8574 I²C expander, usually at address
0x27 or 0x3F; the firmware finds it) takes four jumper wires. On Freenove's
GPIO extension board, they all go on the left side:

| LCD pin | Board pin |
|---|---|
| GND | GND |
| VDD | 5V |
| SDA | GPIO 13 |
| SCL | GPIO 14 |

GPIO 13 and 14 keep clear of the camera connector (which uses 21 and 22, the
usual I²C pins), the PSRAM (16, 17) and the strapping pins.

The module needs 5 V (its contrast is poor at 3.3 V) and pulls SDA and SCL up
to 5 V, but the ESP32's pins are 3.3 V. Put a BSS138 I²C level shifter
between them: LV to 3V3, HV to 5V, GND to both, and SDA and SCL through it.
Wired straight, the backpack's pull-ups push about 0.3 mA into the ESP32's
clamp diodes. That usually works, and Freenove's own tutorial does it, but
it's out of spec.

The WROVER has no SD slot, so it loads the index built into the firmware.
The `lcdprobe` binary looks for the LCD on the I²C bus (listing whatever else
answers if it isn't found) and writes a test line, to check the wiring.

The `sdprobe` binary helps on other boards: it tries the common SDMMC and SPI
pin sets and reports which one mounts a card.

## The displays

### E-ink

The panel shows each stop's name (or its `title` from `pocket.toml`) and
stop ID in a black bar, then its next buses: route, headsign, and clock time.
The available rows are shared out among the stops. Times are bold when they
come from real-time data and red when the bus is 2 or more minutes late,
canceled, or skipping the stop. A `~` marks a headway estimate. The footer
says "OneBusAway Pocket" and when the board was drawn.

A tricolor refresh takes about 15 s and flashes the screen, so the firmware
redraws only when the board changes, and at most every 3 minutes
(`MIN_REFRESH`). Clock times, unlike countdowns, stay right between
refreshes. The serial port still gets the full text board every 30 s.

The fonts are X11 bitmap Helvetica (via U8g2), whose license requires its
copyright and permission notice to ship with the firmware: see
[NOTICE](../../NOTICE). Adding a font means checking its license there and in
both `deny.toml` files (the repo's and this crate's).

To preview the board on a desktop, `oba-pocket screen board.png` (from the
repo root) draws it from live data with the same code, scaled up 3×.
Characters the fonts lack are folded (an en dash to `-`, `Ł` to `L`) or
shown as `?`.
`FLIP_DISPLAY` in `src/board_feather.rs` turns the image 180° for an upside-down
mount.

### LCD

The top row shows the stop's name (or its `title`), cut to 16 characters.
The bottom row shows a route and as many of its next times as fit. The
screen steps every 3 s through each stop's routes, soonest first, then the
next stop:

```
South Lake Union
C  6m 14m 24m
```

There's no room for destinations, so give stops a `title` that says the
direction (say, "SLU northbound") when it matters. Times count down in
minutes (`now` when it's due), recomputed each time a screen is shown. `~`
marks a headway estimate; `canc` and `skip` mark a canceled trip and a
skipped stop. Route names longer than 4 characters shorten to their first
word (`C Line` shows as `C`). The LCD rotates on its own thread, so it keeps
counting through a poll's download, and the serial log prints its screens
after each poll. Text is folded to ASCII (`Côte` shows as `Cote`, an en
dash as `-`); anything left outside ASCII shows as `?`. `oba-pocket lcd`
(from the repo root) prints the screens from live data.

## Other displays and boards

See [Adapting OneBusAway Pocket to your display](../../docs/adapting.md):
previewing a layout on a desktop, rewiring the LCD, adding a pixel display
with an embedded-graphics driver, and registering a new board. Each board
module (`src/board_*.rs`) implements the `Display` trait in
`src/display.rs`, which is all `main.rs` uses.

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
3. `mise run flash` builds, flashes, and opens the serial monitor. For the
   WROVER and LCD, `mise run flash-lcd`.

On the Feather, on first boot (and after reflashing with a different index), the device installs
the index on the SD card at `/sdcard/pocket/index.obax`, then loads it from
there, decoding as it reads. Building the index on the device from the GTFS
zip is milestone 4.

## Memory

PSRAM is enabled when present (`CONFIG_SPIRAM_IGNORE_NOTFOUND` lets boards
without it boot too). On the Feather V2 (2 MB PSRAM) with two West Seattle
stops (535 trips), free heap stays above 2.1 MB through a poll and a refresh;
the e-ink frame is 8 KB.

Measured earlier on a classic ESP32 board (4 MB PSRAM mapped) with King County
Metro and two downtown stops (1,384 trips):

| Stage | Internal RAM only | With PSRAM |
|---|---|---|
| Boot | 249 KB | 4.3 MB |
| Index loaded | 99 KB (index: 116 KB) | 4.2 MB |
| Wi-Fi up (card unmounted) | 91 KB | 4.2 MB |
| Lowest during a poll | 22–24 KB | 4.0 MB |

A poll of both feeds takes about 22 seconds at rush hour, mostly downloading
the 1.15 MB TripUpdates feed.

On internal RAM alone there isn't room to hold the last poll's data through
the next download, so without PSRAM carry-forward (predicting a trip for a few
minutes after it drops out of the feed) is off, and such trips show their
schedule. With PSRAM it's on, and each poll drops the last poll's record for a
trip as soon as it decodes the new one, so the two polls' records are never
both held in full (the core's `carry_forward_memory` test). Whether that's
enough to turn it on without PSRAM needs measuring on a board: the last poll
is still held whole through the next TLS handshake. The trimmed Wi-Fi and
mbedTLS buffers in `sdkconfig.defaults` are what make the internal-RAM-only
case fit.

### Feeds cut off partway

A feed that arrives with a `Content-Length` or in chunks (King County
Metro's S3 feeds send `Content-Length`) is rejected if the connection closes
before its end. For that poll, a board with PSRAM keeps the trips decoded
before the cut and carries the rest forward from the last poll, and one
without PSRAM shows their schedule. A server that sends neither just closes the connection when the
body ends, so a drop partway through looks like a clean end. If the cut
falls between two entities, the feed still decodes, missing the trips after
the cut, and GTFS-RT has no entity count to tell. With PSRAM, carry-forward
fills those trips in from the last poll; without it, they show their
schedule for that poll. Rejecting such a feed wouldn't help a board without
PSRAM: every trip would show its schedule instead of only the missing ones.

`scripts/serial-log.py` resets the board and prints its log without an
interactive terminal.
