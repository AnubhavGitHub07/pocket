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
