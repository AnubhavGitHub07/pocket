# Adapting OneBusAway Pocket to your display

OneBusAway Pocket ships with two reference builds: a 2.13" tricolor e-ink
panel on an Adafruit Feather, and a 16×2 character LCD on a Freenove
ESP32-WROVER (see [the firmware README](../crates/oba-pocket-esp32/README.md)).
This guide is for running it on something else. Most of the work is already
done for you. The arrivals logic, the layouts, and the text handling are
shared and tested on a desktop. What you add is the part that only your
hardware knows: how to push pixels or characters to it.

## How it fits together

```
GTFS + GTFS-RT ──► arrivals ──► a layout ──────────────► your display
                   (core)       (core, any size)          (firmware: a Display
                                                           impl + a driver)
  - screen::Board   pixel displays, any size, any colours
  - lcd::screens    character LCDs, any cols × rows
  - render::board   plain text (serial log, terminal)
```

- **`oba_pocket_core::display`** has the poll's buses in a form any display
  can use. `Snapshot` is an owned copy that a display can keep between
  polls to recompute countdowns. `Departure` is one bus as a layout sees it.
- **`oba_pocket_core::screen`** lays out the pixel board on any
  [`embedded-graphics`](https://docs.rs/embedded-graphics-core) `DrawTarget`.
  It draws `Role`s (paper, ink, alert), and your display maps those to its
  own colours. A `Panel` gives the size, the fonts and metrics (`Layout`),
  and clock times or countdowns (`TimeStyle`).
- **`oba_pocket_core::lcd`** lays out character screens for a `Geometry`
  (`cols`, `rows`).
- **`oba_pocket_core::text`** folds what feeds send (en dashes, curly
  quotes, accents) to what a display can draw. Both layouts already do
  this.
- **The firmware's `Display` trait** (`crates/oba-pocket-esp32/src/display.rs`)
  is all `main.rs` needs from a board: `status`, `prepare` and `show`, and
  optionally `failed`. A display that keeps its image without power (e-ink)
  should draw something in its board's `setup`, or it shows the last
  session's times until the first poll (`Board::waiting` builds a board for
  that).

## Step 0: see it before you build it

Every layout can be previewed on a desktop from your own feed, with the same
code the device runs. With the repo's `pocket.toml` set up:

```sh
# A pixel display: your size; --mono for two colours; --countdown if it
# redraws at least every minute (OLED, TFT, fast e-ink).
cargo run -p oba-pocket -- screen preview.png --size 128x64 --mono --countdown

# A character LCD.
cargo run -p oba-pocket -- lcd --size 20x4
```

| | |
|---|---|
| ![250×122 tricolor, clock times](img/board-250x122.png) | The reference e-ink, `screen` with no options |
| ![296×128, countdown](img/board-296x128.png) | `--size 296x128 --countdown` |
| ![128×64 mono, countdown](img/board-128x64-mono.png) | `--size 128x64 --mono --countdown`: late times inverted |

Displays under about 100 px tall or 200 px wide get `Layout::SMALL` (8 px
Helvetica throughout). Others get the reference layout. Text is folded to
the layout's `charset` (Latin-1 for these fonts; set it to match fonts you
choose), and an LCD's to its `Geometry::charset` (ASCII on the usual ROM).
Headsigns drop out when a row is too narrow for them.

## Pick your path

### A. A character LCD (HD44780, usually with a PCF8574 "I²C backpack")

- **A 16×2 on different pins:** change the two pins in `setup` in
  `src/board_wrover.rs`. The driver scans for the backpack's address.
- **Another ESP32 board:** the WROVER build has nothing WROVER-specific
  apart from those pins. Build with `--features wrover-lcd` and wire SDA
  and SCL to free GPIOs. Avoid strapping pins, flash pins (6-11) and, on
  WROVER modules, the PSRAM pins (16, 17).
- **Another size (20×4, 16×4, 40×2):** the layout in core already handles
  it. A 20×4 shows a stop and three routes per screen, as
  `oba-pocket lcd --size 20x4` shows. The firmware driver (`src/lcd.rs`) is
  still written for 2 rows. Set its `SIZE` (e.g. `Geometry::LCD_2004`), and set `ROW_START` to
  your module's row addresses: `0x00, 0x40, 0x14, 0x54` for 20×4, or
  `0x00, 0x40, 0x10, 0x50` for 16×4. The rest follows `SIZE`. We haven't run this on hardware yet, so please report back.

### B. A pixel display with an embedded-graphics driver

This covers most hobby displays: SSD1306/SH1106 OLEDs (`ssd1306`, `sh1106`),
ST7789/ILI9341 TFTs (`mipidsi`), Waveshare and GoodDisplay e-ink
(`epd-waveshare`), Sharp memory LCDs, and more.

1. **Add the driver crate** to `crates/oba-pocket-esp32/Cargo.toml`. Check
   that it passes `mise run deny-firmware`. The ESP-IDF HAL implements
   `embedded-hal` 1.0, which is what current drivers use.
2. **Write a board module**, `src/board_<name>.rs`. Copy whichever
   reference board is closer:
   - **Slow refresh** (tricolor or full-refresh e-ink): copy
     `board_feather.rs`. Use `TimeStyle::Clock`, and redraw only when the
     `Board` changes and a minimum interval has passed. Return
     `Option<Board>` from `prepare` so nothing gets built during the
     cooldown.
   - **Fast refresh** (OLED, TFT, LCD, partial-refresh e-ink): copy
     `board_wrover.rs`. Use `TimeStyle::Countdown`. Keep the `Snapshot`
     that `prepare` returns, built with `panel.rows_that_fit(1)` buses
     per route so one route can fill the screen. Redraw on a thread every few seconds with
     `Board::for_snapshot(&snapshot, unix_now(), &panel)`, so the
     countdowns keep moving through a poll's ~20 s download.
3. **Draw through `Mapped`**, which turns the board's roles into your
   driver's colours:

   ```rust
   use oba_pocket_core::screen::{AlertStyle, Board, Mapped, Panel, Role, TimeStyle};

   // Once, in setup. A two-colour display draws alerts inverted.
   let mut panel = Panel::new(Size::new(128, 64), TimeStyle::Countdown);
   panel.layout.alert = AlertStyle::Inverse;

   // Each redraw.
   let board = Board::for_snapshot(&snapshot, unix_now(), &panel);
   let mut target = Mapped::new(&mut oled, |role| match role {
       Role::Paper => BinaryColor::Off,
       Role::Ink | Role::Alert => BinaryColor::On,
   });
   board.draw_on(&mut target, &panel, updated)?;
   oled.flush()?; // if your driver buffers
   ```

   On a colour TFT, map `Role::Alert` to red and leave `AlertStyle::Color`
   as it is.
4. **Register the board** (see below).

### C. A display with no embedded-graphics driver

Implement `DrawTarget<Color = Role>` over a buffer in the controller's own
format, then send that buffer. `screen::Frame` and `src/epd.rs` do this for
the SSD1680. Frame packs pixels into the controller's two bit planes, and
epd.rs sends them with the controller's init sequence. Override
`fill_solid` if your controller can fill rectangles quickly.

## Registering a board

1. `Cargo.toml`: add a feature, e.g. `oled-ssd1306 = []`, with a comment
   naming the hardware.
2. `src/main.rs`: add the feature to the two `compile_error!` checks, and add
   a `#[cfg_attr(feature = "...", path = "board_<name>.rs")]` line above
   `mod board;`.
3. `crates/oba-pocket-esp32/mise.toml`: add `build-<name>` and
   `flash-<name>` tasks like the LCD's.
4. `.github/workflows/firmware.yml`: add the feature to the `board` matrix,
   so CI keeps building it.
5. Add your hardware to the table below and to the firmware README.

## Things to know

- **Memory.** A classic ESP32 without PSRAM has about 22 KB free at the
  lowest point of a poll (see the firmware README). Weigh your display's
  framebuffer against that. A 128×64 mono OLED takes 1 KB and a 296×128
  mono e-ink 4.7 KB. A 320×240 RGB565 TFT would take 150 KB, so draw
  straight to the panel (`mipidsi` does) or use a board with PSRAM. Build
  what you show in `prepare`, while the arrivals still exist, and allocate
  the framebuffer in `show`, after they're freed.
- **Fonts.** The board uses X11 Helvetica bitmaps from U8g2. Their
  license notice ships in [NOTICE](../NOTICE) and is declared in both
  `deny.toml` files. A `Layout` can use other U8g2 fonts, but check each
  one's license, add it to NOTICE, and update the `clarify` entries.
- **Pins are constants,** named once in the board's `setup`. cfg.toml is
  compiled in, so moving pins to it wouldn't save a rebuild. It would also
  take `unsafe` pin stealing, which can't check for input-only, flash or
  PSRAM pins.
- **Other chips.** The core is `no_std` and builds for bare-metal targets
  (CI checks `thumbv7em-none-eabihf`). The firmware targets the classic
  ESP32 on ESP-IDF. The ESP32-S3, C3 and C6 should need only `MCU` and the
  target in `.cargo/config.toml` (and the C3/C6 don't need the Xtensa fork).
  That hasn't been tried yet.

## Tested hardware

| Display | Board | Build | Tested by |
|---|---|---|---|
| Adafruit 2.13" HD tricolor e-ink FeatherWing (250×122, SSD1680) | Adafruit ESP32 Feather V2 | `feather-eink` | maintainers |
| 16×2 I²C character LCD (HD44780 + PCF8574) | Freenove ESP32-WROVER | `wrover-lcd` | maintainers |

Got it running on something else? Open a pull request adding a row.
