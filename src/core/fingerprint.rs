//! The document's content fingerprint (task 155): a stable identity
//! for the bookmark store that survives relocating or renaming the
//! file. It covers the file's size, its first and last 64 KiB, and the
//! page count — two small reads at the file's ends, so a huge document
//! costs the same as a small one. It is an identity, not a security
//! measure: the 64-bit FNV-1a below has to be stable across versions
//! and tell real documents apart, not resist an adversary.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The bytes read from each end of the file.
const EDGE: usize = 64 * 1024;

/// The fingerprint of the file at `path` as `pages` pages: a hex
/// string carrying the size, the FNV-1a hash of (size, head, tail,
/// page count), and the page count — debuggable by eye in the yaml.
/// `None` when the file cannot be read (missing, a directory, …): the
/// caller then has no identity for it and the store keeps its
/// path-only behaviour for it.
pub fn fingerprint(path: &Path, pages: usize) -> Option<String> {
    let size = std::fs::metadata(path).ok()?.len();
    let mut file = std::fs::File::open(path).ok()?;
    // The head: up to `EDGE` bytes from the start. `by_ref` keeps the
    // file for the tail read below.
    let mut head = Vec::new();
    file.by_ref()
        .take(EDGE as u64)
        .read_to_end(&mut head)
        .ok()?;
    // The tail: up to `EDGE` bytes from the end; a file shorter than
    // `EDGE` reads whole at both ends.
    let mut tail = Vec::new();
    file.seek(SeekFrom::Start(size.saturating_sub(EDGE as u64)))
        .ok()?;
    file.read_to_end(&mut tail).ok()?;
    let mut hash = FNV_OFFSET;
    hash = fnv1a(hash, &size.to_le_bytes());
    hash = fnv1a(hash, &head);
    hash = fnv1a(hash, &tail);
    hash = fnv1a(hash, &pages.to_le_bytes());
    Some(format!("{size:x}-{hash:016x}-{pages}"))
}

/// FNV-1a, 64 bit: the offset basis and the prime.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Fold `bytes` into the hash, one byte at a time.
fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A file in the system temp dir, unique to `test`, never the real
    /// `$HOME` — removed first (a leftover from a crashed run) and
    /// after the test.
    fn temp_file(test: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "provoli-fingerprint-{test}-{}.pdf",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn write(path: &Path, bytes: &[u8]) {
        let mut file = std::fs::File::create(path).expect("file creates");
        file.write_all(bytes).expect("bytes write");
    }

    #[test]
    fn a_copy_at_another_path_has_the_same_fingerprint() {
        let a = temp_file("copy");
        let b = temp_file("copy-2");
        write(&a, b"%PDF-1.7 some document bytes");
        std::fs::copy(&a, &b).expect("copy");
        assert_eq!(fingerprint(&a, 2), fingerprint(&b, 2));
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }

    #[test]
    fn different_content_hashes_differently() {
        let a = temp_file("diff-a");
        let b = temp_file("diff-b");
        write(&a, b"%PDF-1.7 document one");
        write(&b, b"%PDF-1.7 document two");
        assert_ne!(fingerprint(&a, 1), fingerprint(&b, 1));
        // The same bytes under a different page count differ too.
        assert_ne!(fingerprint(&a, 1), fingerprint(&a, 2));
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }

    #[test]
    fn an_empty_file_still_hashes() {
        let a = temp_file("empty");
        write(&a, b"");
        assert!(fingerprint(&a, 0).is_some());
        let _ = std::fs::remove_file(&a);
    }

    #[test]
    fn a_missing_file_has_no_fingerprint() {
        let missing = std::env::temp_dir().join("provoli-fingerprint-none.pdf");
        assert_eq!(fingerprint(&missing, 1), None);
    }
}
