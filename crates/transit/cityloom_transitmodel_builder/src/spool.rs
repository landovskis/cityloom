//! A download on its way to a temporary file, hashed and counted as it goes, so that no feed is held whole in memory.
//! The file is removed when what holds it is dropped, whether the download finished or not.
use std::io::Write;

use sha2::{Digest, Sha256};
use tempfile::{NamedTempFile, TempPath};

use crate::TransitError;

/// Logs why the temporary file failed, by the error's kind only (its message can carry the path).
fn disk_error(step: &'static str, e: std::io::Error) -> TransitError {
    tracing::error!(step, kind = ?e.kind(), "a transit feed's temporary file failed");
    TransitError::Store
}

/// A finished download: its file, the lower-case hex SHA-256 of its bytes and how many they are.
#[derive(Debug)]
pub struct Download {
    pub file: TempPath,
    pub sha256: String,
    pub byte_size: u64,
}

/// A download being written, of at most `max` bytes.
pub struct Spool {
    file: NamedTempFile,
    hash: Sha256,
    written: u64,
    max: u64,
}

impl Spool {
    pub fn new(max: u64) -> Result<Spool, TransitError> {
        let file = NamedTempFile::new().map_err(|e| disk_error("create", e))?;
        Ok(Spool { file, hash: Sha256::new(), written: 0, max })
    }

    /// Adds the next bytes; `TooLarge` when they pass the cap, `Store` when the file does not take them.
    pub fn push(&mut self, chunk: &[u8]) -> Result<(), TransitError> {
        let written = self.written + chunk.len() as u64;
        if written > self.max {
            return Err(TransitError::TooLarge);
        }
        self.file.write_all(chunk).map_err(|e| disk_error("write", e))?;
        self.hash.update(chunk);
        self.written = written;
        Ok(())
    }

    pub fn finish(mut self) -> Result<Download, TransitError> {
        self.file.flush().map_err(|e| disk_error("flush", e))?;
        // Closes the file; what is left is its path, which removes it when dropped.
        Ok(Download { file: self.file.into_temp_path(), sha256: hex::encode(self.hash.finalize()), byte_size: self.written })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_are_written_in_order_hashed_and_counted() {
        let mut spool = Spool::new(10).unwrap();
        spool.push(b"PK").unwrap();
        spool.push(b" feed").unwrap();
        let done = spool.finish().unwrap();
        assert_eq!(std::fs::read(&done.file).unwrap(), b"PK feed");
        assert_eq!(done.byte_size, 7);
        assert_eq!(done.sha256, hex::encode(Sha256::digest(b"PK feed")));
    }

    #[test]
    fn one_byte_over_the_cap_is_too_large() {
        let mut spool = Spool::new(4).unwrap();
        spool.push(b"1234").unwrap();
        assert_eq!(spool.push(b"5"), Err(TransitError::TooLarge));
    }

    #[test]
    fn the_file_is_removed_with_the_download_or_an_unfinished_spool() {
        let done = Spool::new(10).unwrap().finish().unwrap();
        let path = done.file.to_path_buf();
        assert!(path.exists());
        drop(done);
        assert!(!path.exists());

        let mut spool = Spool::new(1).unwrap();
        let path = spool.file.path().to_path_buf();
        assert_eq!(spool.push(b"12"), Err(TransitError::TooLarge));
        drop(spool);
        assert!(!path.exists());
    }

    #[test]
    fn a_write_that_fails_is_our_fault_not_the_feeds() {
        let mut spool = Spool::new(10).unwrap();
        // The same file opened for reading only refuses the write.
        let (_, path) = spool.file.into_parts();
        spool.file = NamedTempFile::from_parts(std::fs::File::open(&path).unwrap(), path);
        assert_eq!(spool.push(b"PK"), Err(TransitError::Store));
    }
}
