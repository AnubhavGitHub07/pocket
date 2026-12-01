# OneBusAway Pocket: Vision

**Status:** Draft vision, from discussion on 2026-11-30
**Author:** Aaron Brethorst (with Claude)
**Related:** `esp32-arrivals-design.md` (first concrete target)

---

## 1. The idea

**OneBusAway Pocket** (short: OBA Pocket; crate prefix `oba-pocket`) is a stripped-down OneBusAway experience that runs entirely on the rider's own device, straight from an agency's public GTFS and GTFS-RT feeds, with no OneBusAway server.

It is a Rust crate plus a family of open source app wrappers: an ESP32 desk gadget, iOS and Android apps, and desktop apps for macOS, Windows, and Linux.

The audience is hobbyists and enthusiasts willing to track down their agency's feed URLs. The aim is to **give people a taste of OneBusAway and make them want more**, not to replicate a full OBA deployment.

### Why it matters

- There are relatively few OBA servers in the world. Most regions with GTFS-RT feeds have no OBA deployment.
- OBA Pocket lets anyone get a genuinely good OBA-style arrivals experience for their stop today, with zero infrastructure.
- Each OBA Pocket user in a new region is a signal of demand and a potential entry point for OTSF: a community deployment, an agency conversation, or an OBACloud customer.

---

## 2. Principles

1. **Taste, not the full meal.** OBA Pocket does one thing very well: arrivals for a few stops you care about. Everything else points to a real OBA deployment.
2. **Same logic as OBA.** The arrivals engine mirrors the business logic of OBA's `arrivals-and-departures-for-stop`. If OBA Pocket and an OBA server disagree about a bus, that's a bug.
3. **Smallest target first.** Design the core for the ESP32 (520 KB RAM). Anything that works there works everywhere. Bigger platforms are a bonus, not the design center.
4. **One core, many shells.** All transit logic lives in one crate. Platform wrappers handle only networking, storage, time, UI, and scheduling.
5. **No server, ever.** Not ours, not the user's. Only the agency's feeds.

---

## 3. Architecture

```text
                      ┌────────────────────────────┐
                      │      oba-pocket-core       │
                      │ no_std + alloc, pure logic │
                      │                            │
                      │  GTFS streaming parse      │
                      │  stop/route filtering      │
                      │  compact index build/load  │
                      │  GTFS-RT skip + match      │
                      │  arrivals engine           │
                      │  service-day / tz math     │
                      └─────────────┬──────────────┘
                     traits: ByteSource, IndexStore, Clock
          ┌───────────────┬──────────┴────┬───────────────┐
          │               │               │               │
   oba-pocket-esp32  oba-pocket-ffi  oba-pocket-cli  oba-pocket-desktop
   ESP-IDF std       UniFFI          terminal +      Tauri or native
   device            bindings        parity harness  (future)
                      │       │
                    Swift   Kotlin
                    (iOS)   (Android)
```

### Core crate

- `no_std + alloc`, no I/O. Takes bytes in, returns arrivals.
- Platform environment supplied via small traits (byte sources, index storage, clock).
- Everything streaming, even though desktops could load more into memory, so the same code path is tested everywhere.
- The ESP32 design doc (§4.1, §6–§8) defines the core's index format and arrivals logic.

### Bindings and wrappers

| Platform | Approach | Notes |
|---|---|---|
| ESP32 | `oba-pocket-esp32` binary on ESP-IDF std | First target; see ESP32 design doc |
| iOS | UniFFI → Swift; SwiftUI app | Native UI; fits existing Swift/SwiftUI experience |
| Android | UniFFI → Kotlin; Jetpack Compose app | Native UI |
| macOS / Windows / Linux | Tauri app, or native per platform | A CLI ships first for testing and power users |
| CLI | `oba-pocket-cli` | Doubles as the parity test harness |

UniFFI (from Mozilla) generates Swift and Kotlin bindings from one Rust interface definition, so iOS and Android stay truly native rather than cross-platform UI.

---

## 4. Scope boundary

The stop-plus-routes filter is the natural "taste" boundary.

### In scope

- Arrivals for a handful of saved stops (one or two on ESP32; a few favorites on phones and desktops)
- Optional route filter per stop
- Scheduled + real-time predictions, minutes away, early/late status
- Canceled trips and skipped stops
- Service alerts for saved stops/routes (later)
- Bring-your-own feed URLs, with an optional feed catalog for discovery

### Out of scope (point to a real OBA deployment)

- Trip planning
- Network-wide maps and live vehicle maps
- Search across all stops, routes, or the whole network
- Multi-agency or regional merging
- Accounts, sync, push notifications from a server
- Anything requiring a backend

On phones and desktops, the filter can relax from "one stop" to "a few favorites," but the capability set should not grow beyond the list above. The upgrade path is a clear "Want more? Find or start a OneBusAway deployment for your region" prompt.

---

## 5. What changes beyond the ESP32

| Concern | ESP32 | Phones | Desktop |
|---|---|---|---|
| Binding constraint | RAM, processing time | Battery, background limits | Basically none |
| Static rebuild | Nightly, minutes, on SD | Opportunistic (charging + Wi-Fi), background tasks | On launch or daily |
| RT polling | Continuous, ~30 s | Foreground only; widgets/Live Activities refresh on OS terms | While open |
| Storage | SD card | App sandbox | App data dir |
| Onboarding | Config file → captive portal | In-app feed picker | In-app feed picker |

Phone-specific notes:

- **iOS background limits.** Static rebuilds must run via `BGProcessingTask` (charging, Wi-Fi). Real-time only refreshes in the foreground, or on the OS's schedule for widgets.
- **Widgets and Live Activities** are a natural fit for "my one bus," and match the desk-gadget experience on a phone.
- **App Store review.** Bring-your-own-feed apps are easier to justify when the user picks their feed from a catalog or enters it. A feed catalog backed by Mobility Database or Transitland would help onboarding a lot.
- **Large feeds on phones.** Download size on cellular matters; prefer Wi-Fi for static updates.

---

## 6. Feed discovery

The biggest usability hurdle for non-experts is finding feed URLs. Options, in rough order of effort:

1. Manual URL entry (MVP).
2. Bundled or fetched catalog from Mobility Database / Transitland, searchable by city or agency.
3. Location-based suggestion ("feeds near you").

Some agencies require API keys for GTFS-RT; the config needs a place for headers or key parameters.

---

## 7. Relationship to OneBusAway and OTSF

- **Funnel, not competitor.** OBA Pocket should make full OBA more attractive, not less. Every app surface carries the "want more?" path.
- **Branding.** OneBusAway branding with a clear "Pocket" distinction, so users understand it's the lightweight edition.
- **Demand signal.** Opt-in, privacy-respecting signals of which regions/feeds are used could tell OTSF where to focus (needs careful thought; default off).
- **Shared logic.** The parity harness keeps OBA Pocket honest against Maglev / the Java server. Over time, the core could also serve as a reference implementation of OBA's arrivals logic.
- **Contributor on-ramp.** A small, self-contained Rust crate is a good GSoC or volunteer project.

---

## 8. Open questions

1. Name: settled on **OneBusAway Pocket** (2026-11-30). Confirm trademark and app-store name availability.
2. Desktop: Tauri, or ship CLI-only until there's demand?
3. Should phone apps use the same tiny index format, or a richer one (still built by the same core) behind a feature flag?
4. How much should OBA Pocket's arrivals logic be formally specified, so Maglev and OBA Pocket can be tested against the same spec?
5. Licensing: settled on **Apache 2.0**, matching OneBusAway (2026-11-30).
6. Feed catalog: depend on Mobility Database's API at runtime, or bundle a periodically updated snapshot?

---

## 9. Phasing

1. **Core + CLI** with parity harness against a Seattle OBA server.
2. **ESP32 device** (see ESP32 design doc).
3. **iOS app** (SwiftUI + widget/Live Activity) via UniFFI.
4. **Android app** (Compose + widget) via UniFFI.
5. **Feed catalog** onboarding.
6. **Desktop** wrapper.
