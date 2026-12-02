//! End-to-end tests: run the binary against local fixture feeds.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

/// 2026-11-30 14:00 PST.
const NOW: &str = "1796076000";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Zips the fixture GTFS directory, optionally nested in a folder like some agencies do.
fn zip_gtfs(dir: &Path, nested: bool) -> PathBuf {
    let path = dir.join("gtfs.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for entry in std::fs::read_dir(fixtures().join("gtfs")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        let name = if nested { format!("feed/{name}") } else { name };
        zip.start_file(name, opts).unwrap();
        zip.write_all(&std::fs::read(entry.path()).unwrap())
            .unwrap();
    }
    zip.finish().unwrap();
    path
}

struct Setup {
    dir: TempDir,
    config: PathBuf,
}

fn setup(stops_toml: &str, trip_updates: Option<&Path>) -> Setup {
    let dir = TempDir::new().unwrap();
    let gtfs = zip_gtfs(dir.path(), false);
    let mut toml = format!("[feeds]\nstatic = {:?}\n", gtfs.display().to_string());
    if let Some(tu) = trip_updates {
        toml += &format!("trip_updates = {:?}\n", tu.display().to_string());
    }
    toml += stops_toml;
    let config = dir.path().join("pocket.toml");
    std::fs::write(&config, toml).unwrap();
    Setup { dir, config }
}

fn run(s: &Setup) -> assert_cmd::assert::Assert {
    Command::cargo_bin("oba-pocket")
        .unwrap()
        .args(["--config", s.config.to_str().unwrap(), "--now", NOW])
        .args(["--cache-dir", s.dir.path().join("cache").to_str().unwrap()])
        .assert()
}

const STOP_1000: &str = "[[stops]]\nstop_id = \"1000\"\n";

#[test]
fn shows_scheduled_and_real_time_arrivals() {
    let s = setup(STOP_1000, Some(&fixtures().join("tripupdates.pb")));
    run(&s)
        .success()
        .stdout(predicate::str::contains("3rd Ave & Pike St (stop 1000)"))
        .stdout(
            predicate::str::is_match(r"7\s+Rainier Beach\s+2:07 PM\s+7 min\s+scheduled").unwrap(),
        )
        .stdout(
            predicate::str::is_match(r"E Line\s+Aurora Village\s+2:12 PM\s+12 min\s+3 min late")
                .unwrap(),
        )
        .stdout(
            predicate::str::is_match(r"E Line\s+Aurora Village\s+2:15 PM\s+15 min\s+canceled")
                .unwrap(),
        );
}

#[test]
fn route_filter_limits_the_list() {
    let s = setup(
        "[[stops]]\nstop_id = \"1000\"\nroutes = [\"200\"]\n",
        Some(&fixtures().join("tripupdates.pb")),
    );
    run(&s)
        .success()
        .stdout(predicate::str::contains("Aurora Village"))
        .stdout(predicate::str::contains("Rainier Beach").not());
}

#[test]
fn several_stops_are_listed_in_order() {
    let s = setup(
        "[[stops]]\nstop_id = \"1001\"\n[[stops]]\nstop_id = \"1000\"\n",
        None,
    );
    let out = run(&s).success().get_output().stdout.clone();
    let out = String::from_utf8(out).unwrap();
    let pine = out.find("3rd Ave & Pine St").unwrap();
    let pike = out.find("3rd Ave & Pike St").unwrap();
    assert!(pine < pike, "{out}");
}

#[test]
fn schedule_only_without_a_real_time_feed() {
    let s = setup(STOP_1000, None);
    run(&s).success().stdout(
        predicate::str::is_match(r"E Line\s+Aurora Village\s+2:09 PM\s+9 min\s+scheduled").unwrap(),
    );
}

#[test]
fn unreachable_real_time_feed_falls_back_to_schedule_with_a_warning() {
    let s = setup(STOP_1000, Some(Path::new("/nonexistent/tripupdates.pb")));
    run(&s)
        .success()
        .stderr(predicate::str::contains("real-time"))
        .stdout(predicate::str::contains("Rainier Beach"));
}

#[test]
fn nested_zip_folders_work() {
    let dir = TempDir::new().unwrap();
    let gtfs = zip_gtfs(dir.path(), true);
    let config = dir.path().join("pocket.toml");
    std::fs::write(
        &config,
        format!(
            "[feeds]\nstatic = {:?}\n{STOP_1000}",
            gtfs.display().to_string()
        ),
    )
    .unwrap();
    let s = Setup { dir, config };
    run(&s)
        .success()
        .stdout(predicate::str::contains("Rainier Beach"));
}

#[test]
fn unknown_stop_is_a_clear_error() {
    let s = setup("[[stops]]\nstop_id = \"4242\"\n", None);
    run(&s)
        .failure()
        .stderr(predicate::str::contains("stop 4242 is not in stops.txt"));
}

#[test]
fn missing_config_is_a_clear_error() {
    Command::cargo_bin("oba-pocket")
        .unwrap()
        .args(["--config", "/nonexistent/pocket.toml"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("/nonexistent/pocket.toml"));
}

#[test]
fn json_output_is_machine_readable() {
    let s = setup(STOP_1000, Some(&fixtures().join("tripupdates.pb")));
    let out = run_with(&s, &["--json"])
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["now"], 1_796_076_000);
    let stop = &v["stops"][0];
    assert_eq!(stop["stopId"], "1000");
    assert_eq!(stop["stopName"], "3rd Ave & Pike St");
    let arrivals = stop["arrivals"].as_array().unwrap();
    let e1 = arrivals.iter().find(|a| a["tripId"] == "E-1").unwrap();
    assert_eq!(e1["routeName"], "E Line");
    assert_eq!(e1["serviceDate"], "2026-11-30");
    assert_eq!(e1["scheduledDeparture"], 1_796_076_540);
    assert_eq!(e1["predictedDeparture"], 1_796_076_720);
    assert_eq!(e1["predicted"], true);
    assert_eq!(e1["status"], "scheduled");
    let seven = arrivals.iter().find(|a| a["tripId"] == "7-1").unwrap();
    assert_eq!(seven["predicted"], false);
    assert!(seven["predictedDeparture"].is_null());
    let e2 = arrivals.iter().find(|a| a["tripId"] == "E-2").unwrap();
    assert_eq!(e2["status"], "canceled");
}

fn run_with(s: &Setup, extra: &[&str]) -> assert_cmd::assert::Assert {
    Command::cargo_bin("oba-pocket")
        .unwrap()
        .args(["--config", s.config.to_str().unwrap(), "--now", NOW])
        .args(["--cache-dir", s.dir.path().join("cache").to_str().unwrap()])
        .args(extra)
        .assert()
}

/// Serves each canned body as one HTTP response (one per connection) and
/// returns the base URL and the request lines it received.
fn serve(bodies: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for body in bodies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
            }
            requests.push(first.trim().to_string());
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
        requests
    });
    (url, handle)
}

/// One entry of OneBusAway's arrivals-and-departures-for-stop, times in ms.
fn oba_arrival(trip: &str, sched_dep_s: i64, predicted_dep_s: Option<i64>) -> String {
    format!(
        r#"{{"tripId":"1_{trip}","serviceDate":1796025600000,"stopSequence":2,
            "scheduledArrivalTime":{s},"scheduledDepartureTime":{s},
            "predictedArrivalTime":{p},"predictedDepartureTime":{p},
            "predicted":{pr},"routeShortName":"x","tripHeadsign":"y","frequency":null}}"#,
        s = sched_dep_s * 1000,
        p = predicted_dep_s.map_or(0, |p| p * 1000),
        pr = predicted_dep_s.is_some(),
    )
}

fn oba_response(arrivals: &[String]) -> String {
    format!(
        r#"{{"code":200,"currentTime":1796076000000,"version":2,
            "data":{{"entry":{{"stopId":"1_1000","arrivalsAndDepartures":[{}]}},"references":{{}}}}}}"#,
        arrivals.join(",")
    )
}

const T: i64 = 1_796_076_000; // 14:00 PST

#[test]
fn parity_passes_when_oba_agrees() {
    let s = setup(STOP_1000, Some(&fixtures().join("tripupdates.pb")));
    let (url, server) = serve(vec![oba_response(&[
        oba_arrival("7-1", T + 7 * 60, None),
        oba_arrival("E-1", T + 9 * 60, Some(T + 12 * 60 + 20)),
        oba_arrival("E-2", T + 15 * 60, None),
    ])]);
    run_with(
        &s,
        &["parity", "--server", &url, "--agency-id", "1", "--key", "k"],
    )
    .success()
    .stdout(predicate::str::contains(
        "Stop 1000 (3rd Ave & Pike St): 3 matched",
    ))
    .stdout(predicate::str::contains("Mismatch rate 0.0%"));
    let requests = server.join().unwrap();
    assert!(
        requests[0].starts_with(
            "GET /api/where/arrivals-and-departures-for-stop/1_1000.json?key=k&time=1796076000000&minutesBefore=5&minutesAfter=35"
        ),
        "{requests:?}"
    );
}

#[test]
fn parity_reports_differences_and_fails_above_the_limit() {
    let s = setup(STOP_1000, Some(&fixtures().join("tripupdates.pb")));
    let (url, server) = serve(vec![oba_response(&[
        oba_arrival("7-1", T + 7 * 60, Some(T + 10 * 60)), // 3 min apart
        oba_arrival("E-1", T + 9 * 60, Some(T + 12 * 60)),
        oba_arrival("E-1", T + 9 * 60, Some(T + 12 * 60)), // OBA duplicate
        oba_arrival("X-9", T + 20 * 60, None),             // we don't have it
    ])]);
    run_with(&s, &["parity", "--server", &url, "--agency-id", "1"])
        .failure()
        .stdout(predicate::str::contains(
            "only in OneBusAway: X-9 (2026-11-30)",
        ))
        .stdout(predicate::str::contains(
            "only in OBA Pocket: E-2 (2026-11-30)",
        ))
        .stdout(predicate::str::contains(
            "7-1 (2026-11-30): OBA Pocket 2:07 PM, OneBusAway 2:10 PM",
        ))
        .stdout(predicate::str::contains("1 duplicate"))
        .stderr(predicate::str::contains(
            "mismatch rate 75.0% is above the 10.0% limit",
        ));
    server.join().unwrap();
}

#[test]
fn parity_treats_an_empty_api_key_as_unset() {
    // GitHub Actions expands a missing secret to an empty string.
    let s = setup(STOP_1000, Some(&fixtures().join("tripupdates.pb")));
    let (url, server) = serve(vec![oba_response(&[])]);
    Command::cargo_bin("oba-pocket")
        .unwrap()
        .env("OBA_API_KEY", "")
        .args(["--config", s.config.to_str().unwrap(), "--now", NOW])
        .args(["--cache-dir", s.dir.path().join("cache").to_str().unwrap()])
        .args([
            "parity",
            "--server",
            &url,
            "--agency-id",
            "1",
            "--max-mismatch-percent",
            "100",
        ])
        .assert()
        .success();
    let requests = server.join().unwrap();
    assert!(requests[0].contains("key=TEST&"), "{requests:?}");
}

#[test]
fn export_index_writes_a_loadable_index() {
    let s = setup(STOP_1000, None);
    let out = s.dir.path().join("out/index.obax");
    run_with(&s, &["export-index", out.to_str().unwrap()])
        .success()
        .stderr(predicate::str::contains("Wrote"));
    let bytes = std::fs::read(&out).unwrap();
    let (index, _) = oba_pocket_core::Index::from_bytes(&bytes).unwrap();
    assert_eq!(index.stops[0].id, "1000");
}

/// A PNG's width and height, from its IHDR chunk.
fn png_size(path: &Path) -> (u32, u32) {
    let b = std::fs::read(path).unwrap();
    assert_eq!(&b[1..4], b"PNG");
    let be = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    (be(16), be(20))
}

#[test]
fn screen_draws_the_feather_board_or_any_size() {
    let s = setup(STOP_1000, Some(&fixtures().join("tripupdates.pb")));
    let wing = s.dir.path().join("wing.png");
    run_with(&s, &["screen", wing.to_str().unwrap()]).success();
    assert_eq!(png_size(&wing), (750, 366));

    let oled = s.dir.path().join("oled.png");
    let args = [
        "screen",
        oled.to_str().unwrap(),
        "--size",
        "128x64",
        "--mono",
        "--countdown",
        "--scale",
        "2",
    ];
    run_with(&s, &args).success();
    assert_eq!(png_size(&oled), (256, 128));

    run_with(&s, &["screen", "x.png", "--size", "128"])
        .failure()
        .stderr(predicate::str::contains("WxH"));
}

#[test]
fn lcd_prints_its_screens_at_any_size() {
    let s = setup(STOP_1000, Some(&fixtures().join("tripupdates.pb")));
    run_with(&s, &["lcd"])
        .success()
        .stdout(predicate::str::contains(
            "+----------------+\n|3rd Ave & Pike S|\n|7  7m           |\n+----------------+",
        ));
    let out = run_with(&s, &["lcd", "--size", "20x4"])
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("|3rd Ave & Pike St   |\n|7  7m"), "{out}");
    assert!(out.lines().all(|l| l.chars().count() == 22), "{out}");
    run_with(&s, &["lcd", "--size", "16x1"])
        .failure()
        .stderr(predicate::str::contains("at least 2 rows"));
}
