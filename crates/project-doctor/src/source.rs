use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sync_bench_kit::{Error, ErrorCode, files};

use crate::project::Project;

/// Build output and dependencies hold other people's projects and code. Test targets, named
/// `…Tests` by Xcode's convention, never ship.
const SKIPPED_FOLDERS: &[&str] = &["DerivedData", "Pods", "Carthage", "build", "node_modules"];

const CONTAINER_PREFIX: &str = "iCloud.";

const XCODEGEN_SPECS: &[&str] = &["project.yml", "project.yaml"];
const TUIST_MANIFEST: &str = "Project.swift";

#[derive(Debug, Default)]
pub(crate) struct Sources {
    pub(crate) projects: Vec<Project>,
    pub(crate) swift: Vec<PathBuf>,
}

/// A container ID written as a string literal in the app's Swift.
#[derive(Debug)]
pub(crate) struct NamedContainer {
    pub(crate) file: PathBuf,
    pub(crate) line: usize,
    pub(crate) id: String,
}

pub(crate) fn find(path: &Path) -> Result<Sources, Error> {
    let mut sources = Sources::default();

    collect(path, &mut sources)?;
    skip_generated(&mut sources.projects);

    sources.projects.sort();
    sources.swift.sort();

    Ok(sources)
}

/// XcodeGen and Tuist write the `.xcodeproj` beside their spec, so where both are present the spec
/// is the source and the project, possibly stale, is left out.
fn skip_generated(projects: &mut Vec<Project>) {
    let spec_folders: BTreeSet<PathBuf> = projects
        .iter()
        .filter(|project| !matches!(project, Project::Xcode(_)))
        .filter_map(|spec| spec.path().parent().map(Path::to_owned))
        .collect();

    projects.retain(|project| {
        let is_generated = matches!(project, Project::Xcode(path)
            if path.parent().is_some_and(|folder| spec_folders.contains(folder)));
        !is_generated
    });
}

fn collect(path: &Path, sources: &mut Sources) -> Result<(), Error> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let is_file = path.is_file();

    if is_file && XCODEGEN_SPECS.contains(&file_name) {
        sources.projects.push(Project::XcodeGen(path.to_owned()));
        return Ok(());
    }
    if is_file && file_name == TUIST_MANIFEST {
        sources.projects.push(Project::Tuist(path.to_owned()));
        return Ok(());
    }

    match path.extension().and_then(|extension| extension.to_str()) {
        Some("xcodeproj") => sources.projects.push(Project::Xcode(path.to_owned())),
        Some("swift") => sources.swift.push(path.to_owned()),
        _ if path.is_dir() => {
            for child in children(path)? {
                let name = child.file_name().unwrap_or_default().to_string_lossy();
                let is_skipped = name.starts_with('.')
                    || name.ends_with("Tests")
                    || SKIPPED_FOLDERS.contains(&name.as_ref())
                    || is_link(&child);

                if !is_skipped {
                    collect(&child, sources)?;
                }
            }
        }
        _ if !path.exists() => return Err(unreadable(path, "no such file or folder")),
        _ => {}
    }

    Ok(())
}

/// A link inside the project is never followed: it could lead out of the repository, to a folder
/// of the whole disk or to a device that never ends.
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

pub(crate) fn unreadable(
    path: &Path,
    cause: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> Error {
    Error::new(ErrorCode::DoctorPathUnreadable, path.display().to_string()).with_cause(cause)
}

/// A literal built by interpolation, like `"iCloud.\(id)"`, isn't a container ID on its own and is
/// left out.
pub(crate) fn named_containers(file: &Path) -> Result<Vec<NamedContainer>, Error> {
    let source = files::read_text(file).map_err(|cause| unreadable(file, cause))?;
    let mut named = Vec::new();

    for (index, line) in source.lines().enumerate() {
        for (start, _) in line.match_indices(&format!("\"{CONTAINER_PREFIX}")) {
            let literal = &line[start + 1..];
            let Some(end) = literal.find('"') else {
                continue;
            };

            let id = &literal[..end];
            let is_plain_id = id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));

            if is_plain_id {
                named.push(NamedContainer {
                    file: file.to_owned(),
                    line: index + 1,
                    id: id.to_owned(),
                });
            }
        }
    }

    Ok(named)
}

pub(crate) fn is_container_id(value: &str) -> bool {
    value.starts_with(CONTAINER_PREFIX) && !value.contains('$')
}

/// Where a finding points, relative to what was checked, or the path as given when that's the file.
pub(crate) fn display(root: &Path, file: &Path) -> String {
    match file.strip_prefix(root) {
        Ok(relative) if !relative.as_os_str().is_empty() => relative.display().to_string(),
        _ => file.display().to_string(),
    }
}
