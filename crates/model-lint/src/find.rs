use std::path::{Path, PathBuf};

use plist::Value;
use sync_bench_kit::{Error, ErrorCode, files};

/// Build output and dependencies hold copies of models, or other people's. Test targets, named
/// `…Tests` by Xcode's convention, hold models that never ship.
const SKIPPED_FOLDERS: &[&str] = &["DerivedData", "Pods", "Carthage", "build", "node_modules"];

#[derive(Debug, Default)]
pub(crate) struct ModelFiles {
    pub(crate) swift: Vec<PathBuf>,
    /// Each Core Data model's `contents` file, the XML Xcode's model editor writes.
    pub(crate) core_data: Vec<PathBuf>,
}

pub(crate) fn model_files(path: &Path) -> Result<ModelFiles, Error> {
    let mut files = ModelFiles::default();

    collect(path, &mut files)?;

    files.swift.sort();
    files.core_data.sort();

    Ok(files)
}

fn collect(path: &Path, files: &mut ModelFiles) -> Result<(), Error> {
    let extension = path.extension().and_then(|extension| extension.to_str());
    let is_file_named_contents = path.file_name().is_some_and(|name| name == "contents");

    match extension {
        Some("swift") => files.swift.push(path.to_owned()),
        Some("xcdatamodeld") => files.core_data.extend(current_versions(path)?),
        Some("xcdatamodel") => files.core_data.push(path.join("contents")),
        _ if is_file_named_contents => files.core_data.push(path.to_owned()),
        _ if path.is_dir() => {
            for child in children(path)? {
                let name = child.file_name().unwrap_or_default().to_string_lossy();
                let is_test_target = name.ends_with("Tests");
                let is_skipped = name.starts_with('.')
                    || is_test_target
                    || SKIPPED_FOLDERS.contains(&name.as_ref())
                    || is_link(&child);

                if !is_skipped {
                    collect(&child, files)?;
                }
            }
        }
        _ if !path.exists() => return Err(unreadable(path, "no such file or folder")),
        _ => {}
    }

    Ok(())
}

/// A link inside the app's source is never followed: it could lead out of the repository, to a
/// folder of the whole disk or to a device that never ends.
fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

fn children(folder: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = std::fs::read_dir(folder).map_err(|cause| unreadable(folder, cause))?;

    entries
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|cause| unreadable(folder, cause))
        })
        .collect()
}

/// A versioned model keeps every version, and only the current one is what the app loads.
fn current_versions(model: &Path) -> Result<Vec<PathBuf>, Error> {
    let marker = model.join(".xccurrentversion");

    if marker.symlink_metadata().is_ok() {
        let current = files::read_plist(&marker)
            .map_err(|cause| {
                Error::new(ErrorCode::LintModelInvalid, marker.display().to_string())
                    .with_cause(cause)
            })?
            .into_dictionary()
            .and_then(|marker| {
                marker
                    .get("_XCCurrentVersionName")
                    .and_then(Value::as_string)
                    .map(str::to_owned)
            })
            .ok_or_else(|| {
                Error::new(ErrorCode::LintModelInvalid, marker.display().to_string())
                    .with_cause("it names no _XCCurrentVersionName")
            })?;

        return Ok(vec![model.join(current).join("contents")]);
    }

    let versions = children(model)?
        .into_iter()
        .filter(|child| {
            child
                .extension()
                .is_some_and(|extension| extension == "xcdatamodel")
        })
        .map(|version| version.join("contents"))
        .collect();

    Ok(versions)
}

pub(crate) fn unreadable(
    path: &Path,
    cause: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> Error {
    Error::new(ErrorCode::LintPathUnreadable, path.display().to_string()).with_cause(cause)
}

/// A file models were read from: as a finding shows it, and where it is on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelFile {
    /// Relative to what was linted, or the path as given when that's the file.
    pub(crate) shown: String,
    pub(crate) path: PathBuf,
}

pub(crate) fn model_file(root: &Path, file: &Path) -> ModelFile {
    let shown = match file.strip_prefix(root) {
        Ok(relative) if !relative.as_os_str().is_empty() => relative.display().to_string(),
        _ => file.display().to_string(),
    };

    ModelFile {
        shown,
        path: file.to_owned(),
    }
}
