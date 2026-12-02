//! Setup's slow steps: downloading the schedule and building the stop map,
//! both cancelable.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use oba_pocket_db::FeedMeta;

use crate::PocketError;
use crate::net::Body;

/// Report download progress at most this often, in bytes.
const REPORT_EVERY: u64 = 256 * 1024;

/// Copies `body` to `dest`, calling `progress(bytes_so_far, total)` as it
/// goes and stopping with [`PocketError::Canceled`] once `cancel` is set.
/// `dest` is removed if the download doesn't finish.
pub fn download(
    body: Body,
    dest: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<(), PocketError> {
    let result = (|| {
        let mut reader = body.reader;
        let mut out = File::create(dest)?;
        let mut buf = vec![0; 64 * 1024];
        let (mut done, mut reported) = (0u64, 0u64);
        progress(0, body.len);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(PocketError::Canceled);
            }
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    return Err(PocketError::Offline {
                        detail: e.to_string(),
                    });
                }
            };
            out.write_all(&buf[..n])?;
            done += n as u64;
            if done - reported >= REPORT_EVERY {
                progress(done, body.len);
                reported = done;
            }
        }
        // No fsync: the file is read straight back and deleted; the
        // database the import writes is what must be durable.
        out.flush()?;
        if done != reported {
            progress(done, body.len);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

/// Imports the zip at `zip` into the database at `db`, reporting the
/// fraction read, and stopping with [`PocketError::Canceled`] once `cancel`
/// is set (checked on every read of the zip; the final indexing step, a few
/// seconds, can't be interrupted, and an import that finishes despite a
/// cancel succeeds). A canceled or failed import leaves the previous
/// database in place.
pub fn import(
    zip: &Path,
    db: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f64),
) -> Result<FeedMeta, PocketError> {
    let file = File::open(zip)?;
    let reader = CancelReader {
        inner: BufReader::new(file),
        cancel,
    };
    let result = oba_pocket_db::import(reader, db, |p| progress(p.fraction()));
    match result {
        // Finished: the new database is in place, even if a cancel came
        // during the final indexing.
        Ok(meta) => Ok(meta),
        Err(_) if cancel.load(Ordering::Relaxed) => Err(PocketError::Canceled),
        Err(e) => Err(e.into()),
    }
}

/// A reader that fails once `cancel` is set, so a long import stops.
struct CancelReader<'a, R> {
    inner: R,
    cancel: &'a AtomicBool,
}

impl<R> CancelReader<'_, R> {
    fn check(&self) -> std::io::Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(std::io::Error::other("canceled"))
        } else {
            Ok(())
        }
    }
}

impl<R: Read> Read for CancelReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.check()?;
        self.inner.read(buf)
    }
}

impl<R: Seek> Seek for CancelReader<'_, R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.check()?;
        self.inner.seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::gtfs_zip_file;

    fn body(bytes: Vec<u8>, len: Option<u64>) -> Body {
        Body {
            reader: Box::new(std::io::Cursor::new(bytes)),
            len,
        }
    }

    #[test]
    fn downloads_with_progress() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("x");
        let data = vec![7u8; 600 * 1024];
        let mut seen = Vec::new();
        download(
            body(data.clone(), Some(data.len() as u64)),
            &dest,
            &AtomicBool::new(false),
            |n, total| seen.push((n, total)),
        )
        .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        let total = Some(600 * 1024);
        assert_eq!(seen.first(), Some(&(0, total)));
        assert_eq!(seen.last(), Some(&(600 * 1024, total)));
        assert!(seen.windows(2).all(|w| w[0].0 < w[1].0), "{seen:?}");
        // Throttled: not one report per 64 KB read.
        assert!(seen.len() <= 4, "{seen:?}");
    }

    #[test]
    fn a_canceled_download_stops_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("x");
        let cancel = AtomicBool::new(false);
        let result = download(
            body(vec![0; 4 * 1024 * 1024], None),
            &dest,
            &cancel,
            |n, _| {
                if n > 0 {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
        );
        assert!(matches!(result, Err(PocketError::Canceled)));
        assert!(!dest.exists());
    }

    #[test]
    fn imports_with_progress() {
        let dir = tempfile::tempdir().unwrap();
        let zip = gtfs_zip_file(dir.path());
        let db = dir.path().join("feed.sqlite");
        let mut fractions = Vec::new();
        let meta = import(&zip, &db, &AtomicBool::new(false), |f| fractions.push(f)).unwrap();
        assert!(meta.stops > 0);
        assert_eq!(fractions.last(), Some(&1.0));
    }

    #[test]
    fn a_canceled_import_keeps_the_previous_database() {
        let dir = tempfile::tempdir().unwrap();
        let zip = gtfs_zip_file(dir.path());
        let db = dir.path().join("feed.sqlite");
        import(&zip, &db, &AtomicBool::new(false), |_| {}).unwrap();
        let before = std::fs::read(&db).unwrap();
        let result = import(&zip, &db, &AtomicBool::new(true), |_| {});
        assert!(matches!(result, Err(PocketError::Canceled)));
        assert_eq!(std::fs::read(&db).unwrap(), before);
    }

    #[test]
    fn a_non_zip_is_not_gtfs() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("page.html");
        std::fs::write(&page, "<html>Not found</html>").unwrap();
        let result = import(
            &page,
            &dir.path().join("feed.sqlite"),
            &AtomicBool::new(false),
            |_| {},
        );
        assert!(matches!(result, Err(PocketError::NotAGtfsZip)));
    }
}
