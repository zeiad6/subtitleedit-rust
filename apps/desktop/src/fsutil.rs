//! Small filesystem helpers shared by the desktop shell's saved state.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The most bytes a recovery payload or the recent-files cache may hold.
///
/// The document loader applies the same ceiling to subtitle files, so a
/// snapshot can never be larger than the file it mirrors.
pub(crate) const MAX_STATE_BYTES: u64 = 64 * 1024 * 1024;

/// The most bytes a JSON sidecar may hold.
pub(crate) const MAX_SIDECAR_BYTES: u64 = 1024 * 1024;

/// Read at most `max_bytes` from a file.
///
/// The workspace forbids unbounded `std::fs::read`; state files come from the
/// user's configuration directory and are capped as strictly as subtitles are.
pub(crate) fn read_capped(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let mut file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(bytes);
        }
        if bytes.len() as u64 + read as u64 > max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the file is larger than {max_bytes} bytes"),
            ));
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
}

/// Write `bytes` to `path` through a temporary file in the same directory and
/// rename it into place.
///
/// A crash in the middle leaves either the old file or the new one, never a
/// half-written list or snapshot. Windows refuses to rename over an existing
/// file, so that branch removes the destination first.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path has no parent directory",
        )
    })?;
    fs::create_dir_all(parent)?;

    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, bytes)?;

    if let Err(error) = fs::rename(&temporary, path) {
        // Windows cannot replace an existing file with a rename. Removing the
        // destination first is the portable fallback; a crash between the two
        // calls costs the old file, not a half-written new one.
        if fs::remove_file(path).is_err() && path.exists() {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        if let Err(second) = fs::rename(&temporary, path) {
            let _ = fs::remove_file(&temporary);
            return Err(second);
        }
    }
    Ok(())
}

/// Remove `path`, treating an already-absent file as success.
pub(crate) fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_atomic_write_replaces_the_old_contents_and_leaves_no_temporary() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("state.bin");

        write_atomic(&path, b"first").expect("the first write");
        write_atomic(&path, b"second").expect("the replacement write");

        assert_eq!(read_capped(&path, 1024).expect("the file reads"), b"second");
        let names: Vec<String> = std::fs::read_dir(directory.path())
            .expect("the directory reads")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into()
            })
            .collect();
        assert_eq!(names, ["state.bin"], "no .tmp file is left behind");
    }

    #[test]
    fn a_write_creates_missing_parent_directories() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("a").join("b").join("state.json");

        write_atomic(&path, b"{}").expect("the nested write");

        assert_eq!(read_capped(&path, 1024).expect("the file reads"), b"{}");
    }

    #[test]
    fn removing_an_absent_file_is_success() {
        let directory = tempfile::tempdir().expect("a temp directory");
        remove_if_exists(&directory.path().join("missing")).expect("an absent file is fine");
    }
}
