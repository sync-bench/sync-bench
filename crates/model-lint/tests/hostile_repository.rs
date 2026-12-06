//! In CI, lint reads a pull request's checkout, so each file it opens may have been made to hang it,
//! fill memory or crash it. Each case ends in a report or a plain error.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use model_lint::lint;
use sync_bench_kit::ErrorCode;

const UNIQUE_MODEL: &str = "@Model\nfinal class Trip {\n    @Attribute(.unique) var code: String = \"\"\n    init() {}\n}\n";
const CLEAN_MODEL: &str =
    "@Model\nfinal class Stop {\n    var name: String = \"\"\n    init() {}\n}\n";

fn scratch(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("sync-bench-lint-{name}-{}", std::process::id()));

    fs::remove_dir_all(&folder).ok();
    fs::create_dir_all(folder.join("app")).unwrap_or_else(|error| panic!("{error}"));
    fs::create_dir_all(folder.join("outside")).unwrap_or_else(|error| panic!("{error}"));
    fs::write(folder.join("app/Stop.swift"), CLEAN_MODEL).ok();
    fs::write(folder.join("outside/Trip.swift"), UNIQUE_MODEL).ok();
    folder
}

fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at)
        .unwrap_or_else(|error| panic!("{}: {error}", at.display()));
}

fn codes(folder: &Path) -> Vec<&'static str> {
    lint(folder)
        .unwrap_or_else(|error| panic!("lint couldn't check: {}", error.to_text()))
        .findings
        .iter()
        .map(|finding| finding.code)
        .collect()
}

fn error_code(path: &Path) -> ErrorCode {
    match lint(path) {
        Ok(report) => panic!("lint read it: {}", report.to_text()),
        Err(error) => error.code,
    }
}

#[test]
fn a_linked_folder_is_not_followed_out_of_the_repository() {
    let folder = scratch("linked-folder");
    link(&folder.join("outside"), &folder.join("app/Shared"));

    assert_eq!(codes(&folder.join("app")), [] as [&str; 0]);
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_linked_swift_file_is_not_read() {
    let folder = scratch("linked-file");
    link(
        &folder.join("outside/Trip.swift"),
        &folder.join("app/Trip.swift"),
    );
    link(Path::new("/dev/zero"), &folder.join("app/Endless.swift"));

    assert_eq!(codes(&folder.join("app")), [] as [&str; 0]);
    assert_eq!(
        error_code(&folder.join("app/Endless.swift")),
        ErrorCode::LintPathUnreadable
    );
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_file_too_large_to_be_source_could_not_check() {
    let folder = scratch("large");
    let file = folder.join("app/Huge.swift");
    fs::write(&file, vec![b'\n'; 17 * 1024 * 1024]).ok();

    assert_eq!(
        error_code(&folder.join("app")),
        ErrorCode::LintPathUnreadable
    );
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_current_version_marker_nested_too_deep_could_not_check() {
    let folder = scratch("deep-marker");
    let model = folder.join("app/Shelf.xcdatamodeld");
    let depth = 200_000;
    fs::create_dir_all(&model).ok();
    fs::write(
        model.join(".xccurrentversion"),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">{}{}</plist>\n",
            "<array>".repeat(depth),
            "</array>".repeat(depth)
        ),
    )
    .ok();

    assert_eq!(error_code(&folder.join("app")), ErrorCode::LintModelInvalid);
    fs::remove_dir_all(&folder).ok();
}

/// roxmltree builds a document with a loop, so a model nested this deep is only unusual XML.
#[test]
fn a_core_data_model_nested_deep_is_read_without_overflowing() {
    let folder = scratch("deep-model");
    let version = folder.join("app/Shelf.xcdatamodel");
    let depth = 200_000;
    fs::create_dir_all(&version).ok();
    fs::write(
        version.join("contents"),
        format!(
            "<model>{}{}</model>\n",
            "<a>".repeat(depth),
            "</a>".repeat(depth)
        ),
    )
    .ok();

    assert!(lint(&folder.join("app")).is_ok());
    fs::remove_dir_all(&folder).ok();
}

/// Run on the old scan, this source took minutes: each `@Model` searched the rest of the file for
/// a class, and each relationship read every property of its target again.
#[test]
fn scanning_takes_time_in_line_with_the_source() {
    let folder = scratch("quadratic");
    let relationships = 30_000;
    let mut source = "@Model\nfinal class Trip {\n".to_owned();
    for index in 0..relationships {
        source.push_str(&format!("    var stop{index}: Stop?\n"));
    }
    source.push_str("}\n@Model\nfinal class Stop {\n");
    for index in 0..relationships {
        source.push_str(&format!("    var name{index}: String = \"\"\n"));
    }
    source.push_str("}\n");
    source.push_str(&"@Model ".repeat(300_000));
    fs::write(folder.join("app/Stop.swift"), source).ok();

    let started = Instant::now();
    let report = lint(&folder.join("app"));
    let took = started.elapsed();

    assert!(report.is_ok());
    assert!(took < Duration::from_secs(10), "lint took {took:?}");
    fs::remove_dir_all(&folder).ok();
}
