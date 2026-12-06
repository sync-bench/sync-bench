//! Reading a file from the repository being checked. In CI that's a pull request's checkout, so
//! every file in it is someone else's: a link to `/dev/zero`, a file of gigabytes or a property list
//! nested a million deep must end in a plain error, not a hang or a crash.

use std::fmt;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

use plist::Value;

/// Far above any project file, model or schema, and small enough to read whole.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// How deep a property list's arrays and dictionaries may nest. Xcode's files stay under ten.
pub const MAX_NESTING: usize = 64;

/// Why a file wasn't read. Each says what it found, why sync-bench stops there and what to do.
#[derive(Debug)]
pub enum ReadError {
    /// A link, folder, device or pipe where a file should be.
    NotAFile {
        found: &'static str,
    },
    TooLarge {
        bytes: u64,
        limit: u64,
    },
    TooDeep,
    Io(std::io::Error),
    Plist(plist::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAFile { found } => write!(
                formatter,
                "it's {found}, and sync-bench reads only regular files, so nothing in a repository can point it at a file elsewhere on this machine. Replace it with the file itself"
            ),
            Self::TooLarge { bytes, limit } => write!(
                formatter,
                "it's {}, and sync-bench reads files of up to {}, far more than any project file holds. Check the path names the file you meant",
                size(*bytes),
                size(*limit)
            ),
            Self::TooDeep => write!(
                formatter,
                "its arrays and dictionaries nest more than {MAX_NESTING} deep, which no file Xcode writes does, and sync-bench stops there rather than run out of stack. Check it's the file Xcode wrote"
            ),
            Self::Io(cause) => cause.fmt(formatter),
            Self::Plist(cause) => cause.fmt(formatter),
        }
    }
}

impl std::error::Error for ReadError {}

fn size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;

    if bytes >= MB {
        format!("{} MB", bytes / MB)
    } else {
        format!("{bytes} bytes")
    }
}

/// The bytes of a regular file no larger than `limit`. A link isn't followed, even to a file.
pub fn read_bytes(path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
    let metadata = std::fs::symlink_metadata(path).map_err(ReadError::Io)?;
    check_regular(&metadata)?;

    let file = File::open(path).map_err(ReadError::Io)?;
    // Checked again on the open file, since the path could change between the two.
    let metadata = file.metadata().map_err(ReadError::Io)?;
    check_regular(&metadata)?;
    if metadata.len() > limit {
        return Err(ReadError::TooLarge {
            bytes: metadata.len(),
            limit,
        });
    }

    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(ReadError::Io)?;

    let read = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if read > limit {
        return Err(ReadError::TooLarge { bytes: read, limit });
    }

    Ok(bytes)
}

fn check_regular(metadata: &std::fs::Metadata) -> Result<(), ReadError> {
    let file_type = metadata.file_type();

    let found = if file_type.is_file() {
        return Ok(());
    } else if file_type.is_symlink() {
        "a symbolic link"
    } else if file_type.is_dir() {
        "a folder"
    } else {
        "a device, pipe or socket"
    };

    Err(ReadError::NotAFile { found })
}

/// A regular file of up to [`MAX_FILE_BYTES`], as UTF-8.
pub fn read_text(path: &Path) -> Result<String, ReadError> {
    let bytes = read_bytes(path, MAX_FILE_BYTES)?;

    String::from_utf8(bytes)
        .map_err(|cause| ReadError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, cause)))
}

/// A property list file in any of Xcode's three formats, read as [`read_bytes`] reads.
pub fn read_plist(path: &Path) -> Result<Value, ReadError> {
    parse_plist(&read_bytes(path, MAX_FILE_BYTES)?)
}

/// The plist crate builds a value with a loop but drops it by recursing, so a value nested deeper
/// than [`MAX_NESTING`] is taken apart here, a level at a time, and never handed on.
pub fn parse_plist(bytes: &[u8]) -> Result<Value, ReadError> {
    let value = Value::from_reader(Cursor::new(bytes)).map_err(ReadError::Plist)?;

    if nests_deeper_than(&value, MAX_NESTING) {
        take_apart(value);
        return Err(ReadError::TooDeep);
    }

    Ok(value)
}

fn nests_deeper_than(value: &Value, limit: usize) -> bool {
    let mut stack = vec![(value, 1)];

    while let Some((value, depth)) = stack.pop() {
        if depth > limit {
            return true;
        }

        match value {
            Value::Array(items) => stack.extend(items.iter().map(|item| (item, depth + 1))),
            Value::Dictionary(entries) => {
                stack.extend(entries.values().map(|entry| (entry, depth + 1)));
            }
            _ => {}
        }
    }

    false
}

/// Drops a value one level at a time, since dropping it whole recurses once per level.
fn take_apart(value: Value) {
    let mut stack = vec![value];

    while let Some(value) = stack.pop() {
        match value {
            Value::Array(items) => stack.extend(items),
            Value::Dictionary(entries) => stack.extend(entries.into_iter().map(|(_, entry)| entry)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{MAX_FILE_BYTES, ReadError, parse_plist, read_bytes, read_plist, read_text};

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("sync-bench-files-{name}-{}", std::process::id()));

        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
        folder
    }

    #[test]
    fn a_link_is_refused_even_to_a_file() {
        let folder = scratch("link");
        let file = folder.join("real.swift");
        let linked = folder.join("Model.swift");
        fs::write(&file, "struct A {}\n").ok();
        std::os::unix::fs::symlink(&file, &linked).ok();

        assert!(read_text(&file).is_ok());
        assert!(matches!(
            read_text(&linked),
            Err(ReadError::NotAFile {
                found: "a symbolic link"
            })
        ));
        fs::remove_dir_all(&folder).ok();
    }

    /// The case that used 8 GB before the read stopped: a model file linked to an endless device.
    #[test]
    fn a_device_is_refused_without_reading_it() {
        let folder = scratch("device");
        let linked = folder.join("Model.swift");
        std::os::unix::fs::symlink("/dev/zero", &linked).ok();

        assert!(matches!(
            read_text(Path::new("/dev/zero")),
            Err(ReadError::NotAFile { .. })
        ));
        assert!(matches!(
            read_text(&linked),
            Err(ReadError::NotAFile { .. })
        ));
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_file_over_the_limit_is_refused() {
        let folder = scratch("large");
        let file = folder.join("Schema.ckdb");
        let over = usize::try_from(MAX_FILE_BYTES).unwrap_or(usize::MAX) + 1;
        fs::write(&file, vec![b' '; over]).ok();

        let error = read_text(&file).err();

        assert!(matches!(error, Some(ReadError::TooLarge { .. })));
        assert!(error.is_some_and(|error| error.to_string().contains("up to 16 MB")));
        assert!(read_bytes(&file, MAX_FILE_BYTES * 2).is_ok());
        fs::remove_dir_all(&folder).ok();
    }

    fn nested(depth: usize) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n{}<string>x</string>{}\n</plist>\n",
            "<array>".repeat(depth),
            "</array>".repeat(depth)
        )
    }

    #[test]
    fn a_plist_nested_too_deep_is_refused_without_overflowing_the_stack() {
        assert!(parse_plist(nested(10).as_bytes()).is_ok());
        assert!(matches!(
            parse_plist(nested(200_000).as_bytes()),
            Err(ReadError::TooDeep)
        ));
    }

    #[test]
    fn a_plist_file_is_read_through_the_same_checks() {
        let folder = scratch("plist");
        let file = folder.join("Info.plist");
        fs::write(&file, nested(200_000)).ok();

        assert!(matches!(read_plist(&file), Err(ReadError::TooDeep)));
        fs::remove_dir_all(&folder).ok();
    }
}
