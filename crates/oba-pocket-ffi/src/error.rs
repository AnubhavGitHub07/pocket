//! What can go wrong, in words a rider can read.

use std::fmt;

/// Everything the app can be told went wrong. Each variant's message (its
/// `Display`, and the `message` Swift sees) is written for riders: show it
/// as is.
#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum PocketError {
    /// No agency is set up yet: run setup first.
    NotSetUp,
    /// The phone couldn't reach the server: offline, a bad host name, a
    /// timeout.
    Offline { detail: String },
    /// The server answered, but with an error status.
    ServerError { status: u16 },
    /// The feed link isn't a web address (or a file, for testing).
    InvalidUrl { url: String },
    /// A custom header can't be sent: its name or value has characters
    /// HTTP doesn't allow (a space in the name, a line break in the value).
    InvalidHeader { name: String },
    /// The link downloaded something, but not a GTFS zip.
    NotAGtfsZip,
    /// The zip is GTFS, but unusable: a missing file or a malformed row.
    BadSchedule { detail: String },
    /// The stop isn't in the schedule (any more).
    UnknownStop { stop_id: String },
    /// Setup was canceled.
    Canceled,
    /// Reading or writing the app's files failed.
    Storage { detail: String },
}

impl fmt::Display for PocketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PocketError::NotSetUp => write!(
                f,
                "OneBusAway Pocket isn't set up yet. Choose your transit agency to start."
            ),
            PocketError::Offline { .. } => write!(
                f,
                "Couldn't connect. Check your internet connection and try again."
            ),
            PocketError::ServerError { status } => write!(
                f,
                "The server answered with an error (HTTP {status}). Check the link and try again."
            ),
            PocketError::InvalidUrl { url } => write!(
                f,
                "\u{201c}{url}\u{201d} isn't a web address. Links start with https://."
            ),
            PocketError::InvalidHeader { name } => write!(
                f,
                "The header \u{201c}{name}\u{201d} can't be sent. Check its name and value for spaces or line breaks."
            ),
            PocketError::NotAGtfsZip => write!(
                f,
                "That link didn't download a GTFS schedule. Check that it points to the agency's GTFS .zip file."
            ),
            PocketError::BadSchedule { detail } => {
                write!(f, "The agency's schedule couldn't be read: {detail}.")
            }
            PocketError::UnknownStop { stop_id } => {
                write!(f, "Stop {stop_id} isn't in this agency's schedule.")
            }
            PocketError::Canceled => write!(f, "Setup was canceled."),
            PocketError::Storage { detail } => {
                write!(f, "Couldn't save to this device: {detail}.")
            }
        }
    }
}

impl std::error::Error for PocketError {}

impl From<std::io::Error> for PocketError {
    fn from(e: std::io::Error) -> Self {
        PocketError::Storage {
            detail: e.to_string(),
        }
    }
}

impl From<oba_pocket_db::Error> for PocketError {
    fn from(e: oba_pocket_db::Error) -> Self {
        use oba_pocket_db::Error as Db;
        match e {
            Db::Zip(_) => PocketError::NotAGtfsZip,
            Db::Gtfs(oba_pocket_core::Error::UnknownStop(stop_id)) => {
                PocketError::UnknownStop { stop_id }
            }
            Db::Gtfs(e) => PocketError::BadSchedule {
                detail: e.to_string(),
            },
            Db::Io(e) => e.into(),
            e @ (Db::Sqlite(_) | Db::NotAFeedDb) => PocketError::Storage {
                detail: e.to_string(),
            },
        }
    }
}

#[cfg(not(target_os = "android"))]
impl From<ureq::Error> for PocketError {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(status) => PocketError::ServerError { status },
            ureq::Error::BadUri(url) => PocketError::InvalidUrl { url },
            e => PocketError::Offline {
                detail: e.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_for_riders() {
        assert_eq!(
            PocketError::ServerError { status: 404 }.to_string(),
            "The server answered with an error (HTTP 404). Check the link and try again."
        );
        // Technical detail stays out of the message.
        let offline = PocketError::Offline {
            detail: "dns error: no such host".into(),
        };
        assert!(!offline.to_string().contains("dns"));
        assert!(
            PocketError::NotSetUp
                .to_string()
                .contains("OneBusAway Pocket")
        );
    }

    #[test]
    fn a_zip_error_means_the_link_was_not_gtfs() {
        let e = oba_pocket_db::Error::Zip(zip_error());
        assert!(matches!(PocketError::from(e), PocketError::NotAGtfsZip));
    }

    #[test]
    fn unknown_stops_are_their_own_error() {
        let e = oba_pocket_db::Error::Gtfs(oba_pocket_core::Error::UnknownStop("42".into()));
        assert!(matches!(
            PocketError::from(e),
            PocketError::UnknownStop { stop_id } if stop_id == "42"
        ));
    }

    #[test]
    fn http_statuses_and_network_failures_are_told_apart() {
        assert!(matches!(
            PocketError::from(ureq::Error::StatusCode(503)),
            PocketError::ServerError { status: 503 }
        ));
        assert!(matches!(
            PocketError::from(ureq::Error::HostNotFound),
            PocketError::Offline { .. }
        ));
    }

    fn zip_error() -> zip::result::ZipError {
        zip::ZipArchive::new(std::io::Cursor::new(b"<html>".to_vec())).unwrap_err()
    }
}
