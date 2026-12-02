//! The rider's feed choice, and what the app remembers between launches.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::PocketError;

/// An extra HTTP header sent with every feed request, such as an API key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// Where an agency publishes its feeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct FeedConfig {
    /// The static GTFS zip: an `https://` link (or, for testing, a
    /// `file://` URL or absolute path).
    pub static_url: String,
    /// GTFS-Realtime Trip Updates, for predicted times.
    pub trip_updates_url: Option<String>,
    /// GTFS-Realtime Vehicle Positions. Saved for later use; arrivals use
    /// Trip Updates only.
    pub vehicle_positions_url: Option<String>,
    /// Sent with every request to the feeds above.
    pub headers: Vec<Header>,
}

/// King County Metro (Seattle), the preset on the Welcome screen.
#[uniffi::export]
pub fn seattle_preset() -> FeedConfig {
    FeedConfig {
        static_url: "https://metro.kingcounty.gov/GTFS/google_transit.zip".into(),
        trip_updates_url: Some(
            "https://s3.amazonaws.com/kcm-alerts-realtime-prod/tripupdates.pb".into(),
        ),
        vehicle_positions_url: Some(
            "https://s3.amazonaws.com/kcm-alerts-realtime-prod/vehiclepositions.pb".into(),
        ),
        headers: Vec::new(),
    }
}

/// How a real-time check went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum RealtimeStatus {
    /// The feed has no Trip Updates link: times are from the schedule.
    NotConfigured,
    /// Trip Updates downloaded and decoded.
    Available,
    /// Trip Updates failed; times fall back to the schedule. `message` is
    /// for riders.
    Unavailable { message: String },
}

/// The most recent real-time fetch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct RealtimeCheck {
    /// Unix time of the fetch.
    pub checked_at: i64,
    pub status: RealtimeStatus,
}

/// What the app keeps in `state.json`: written once setup succeeds, so its
/// presence (with the database) means the app is set up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub config: FeedConfig,
    #[serde(default)]
    pub last_realtime: Option<RealtimeCheck>,
    /// The `source_hash` of the schedule these links were saved with, so a
    /// database left by a setup that failed after the import (before the
    /// links could be saved) isn't paired with the previous agency's links.
    #[serde(default)]
    pub source_hash: Option<String>,
}

impl State {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("state.json")
    }

    /// Where `save` writes before renaming over `path`.
    pub fn tmp_path(dir: &Path) -> PathBuf {
        dir.join("state.json.tmp")
    }

    /// The saved state, or `None` if there is none (or it's unreadable,
    /// which means setting up again).
    pub fn load(dir: &Path) -> Option<State> {
        let text = std::fs::read(Self::path(dir)).ok()?;
        serde_json::from_slice(&text).ok()
    }

    /// Saves atomically: a crash mid-write leaves the previous state.
    pub fn save(&self, dir: &Path) -> Result<(), PocketError> {
        let path = Self::path(dir);
        let tmp = Self::tmp_path(dir);
        let json = serde_json::to_vec_pretty(self).map_err(|e| PocketError::Storage {
            detail: e.to_string(),
        })?;
        // Synced before the rename, so a power loss can't leave an empty
        // state.json in place of the previous one.
        let mut file = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut file, &json)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(State::load(dir.path()), None);
        let state = State {
            config: FeedConfig {
                headers: vec![Header {
                    name: "x-api-key".into(),
                    value: "secret".into(),
                }],
                ..seattle_preset()
            },
            last_realtime: Some(RealtimeCheck {
                checked_at: 1_796_076_000,
                status: RealtimeStatus::Unavailable {
                    message: "down".into(),
                },
            }),
            source_hash: Some("abc".into()),
        };
        state.save(dir.path()).unwrap();
        assert_eq!(State::load(dir.path()), Some(state));
    }

    #[test]
    fn unreadable_state_means_not_set_up() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(State::path(dir.path()), "{ not json").unwrap();
        assert_eq!(State::load(dir.path()), None);
    }
}
