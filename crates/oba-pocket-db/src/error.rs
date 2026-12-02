//! Database error type.

use std::fmt;

/// Everything that can go wrong importing or reading a feed database.
#[derive(Debug)]
pub enum Error {
    /// Reading the zip or writing the database file failed.
    Io(std::io::Error),
    /// The GTFS file is not a readable zip.
    Zip(zip::result::ZipError),
    /// SQLite failed.
    Sqlite(rusqlite::Error),
    /// The feed itself is unusable: a missing file or column, an unreadable
    /// field, an unknown stop or timezone.
    Gtfs(oba_pocket_core::Error),
    /// The file is not a feed database, or one written by another version of
    /// this crate. Import the feed again.
    NotAFeedDb,
}

// Wrapped errors either show their own message (`Io`, `Gtfs`) or are the
// `source` of a short description (`Zip`, `Sqlite`), never both, so a chain
// of causes doesn't repeat itself.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Zip(_) => write!(f, "not a readable GTFS zip"),
            Error::Sqlite(_) => write!(f, "database error"),
            Error::Gtfs(e) => write!(f, "{e}"),
            Error::NotAFeedDb => write!(
                f,
                "not a feed database from this version; import the feed again"
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => e.source(),
            Error::Zip(e) => Some(e),
            Error::Sqlite(e) => Some(e),
            Error::Gtfs(_) | Error::NotAFeedDb => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Zip(e)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

impl From<oba_pocket_core::Error> for Error {
    fn from(e: oba_pocket_core::Error) -> Self {
        Error::Gtfs(e)
    }
}
