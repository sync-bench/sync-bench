//! In CI, doctor reads a pull request's checkout, so each file it opens may have been made to hang
//! it, fill memory or crash it. Each case ends in a report or a plain error.

use std::fs;
use std::path::{Path, PathBuf};

use project_doctor::doctor;
use sync_bench_kit::ErrorCode;

/// A copy of the clean fixture, with a folder beside it standing for the rest of the machine.
fn scratch(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("sync-bench-doctor-{name}-{}", std::process::id()));

    fs::remove_dir_all(&folder).ok();
    copy(Path::new("fixtures/clean"), &folder.join("app"));
    fs::create_dir_all(folder.join("outside")).unwrap_or_else(|error| panic!("{error}"));
    folder
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap_or_else(|error| panic!("{}: {error}", to.display()));

    for entry in fs::read_dir(from).unwrap_or_else(|error| panic!("{error}")) {
        let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
        let target = to.join(path.file_name().unwrap_or_default());

        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap_or_else(|error| panic!("{error}"));
        }
    }
}

fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at)
        .unwrap_or_else(|error| panic!("{}: {error}", at.display()));
}

fn error_code(path: &Path) -> ErrorCode {
    match doctor(path) {
        Ok(report) => panic!("doctor read it: {}", report.to_text()),
        Err(error) => error.code,
    }
}

fn nested_xml(depth: usize) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict><key>com.apple.developer.icloud-services</key>{}{}</dict>\n</plist>\n",
        "<array>".repeat(depth),
        "</array>".repeat(depth)
    )
}

#[test]
fn a_linked_folder_is_not_followed_out_of_the_repository() {
    let folder = scratch("linked-folder");
    fs::write(
        folder.join("outside/Other.swift"),
        "let other = CKContainer(identifier: \"iCloud.dev.example.elsewhere\")\n",
    )
    .ok();
    link(&folder.join("outside"), &folder.join("app/Shared"));

    let report = doctor(&folder.join("app"))
        .unwrap_or_else(|error| panic!("doctor couldn't check: {}", error.to_text()));

    assert!(
        !report.to_text().contains("elsewhere"),
        "{}",
        report.to_text()
    );
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_linked_entitlements_file_is_not_read() {
    let folder = scratch("linked-entitlements");
    let entitlements = folder.join("app/Notes/Notes.entitlements");
    let elsewhere = folder.join("outside/Notes.entitlements");
    fs::rename(&entitlements, &elsewhere).ok();
    link(&elsewhere, &entitlements);

    assert_eq!(
        error_code(&folder.join("app")),
        ErrorCode::DoctorFileUnreadable
    );
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn entitlements_nested_too_deep_could_not_check() {
    let folder = scratch("deep-entitlements");
    fs::write(
        folder.join("app/Notes/Notes.entitlements"),
        nested_xml(200_000),
    )
    .ok();

    assert_eq!(
        error_code(&folder.join("app")),
        ErrorCode::DoctorFileUnreadable
    );
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn an_xcodegen_spec_whose_aliases_multiply_could_not_check() {
    let folder = scratch("yaml-aliases");
    let mut spec = String::from("a: &a [x, x, x, x, x, x, x, x, x, x]\n");
    for level in b'b'..=b'j' {
        let previous = char::from(level - 1);
        let level = char::from(level);
        spec.push_str(&format!(
            "{level}: &{level} [*{previous}, *{previous}, *{previous}, *{previous}, *{previous}, *{previous}, *{previous}, *{previous}, *{previous}, *{previous}]\n"
        ));
    }
    spec.push_str("targets:\n  Notes:\n    settings: *j\n");
    fs::write(folder.join("app/project.yml"), spec).ok();

    assert_eq!(
        error_code(&folder.join("app")),
        ErrorCode::DoctorProjectInvalid
    );
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_tuist_manifest_nested_too_deep_could_not_check() {
    let folder = scratch("deep-manifest");
    let depth = 200_000;
    fs::write(
        folder.join("app/Project.swift"),
        format!(
            "let project = Project(name: \"Notes\", targets: {}{})\n",
            "[".repeat(depth),
            "]".repeat(depth)
        ),
    )
    .ok();

    assert_eq!(
        error_code(&folder.join("app")),
        ErrorCode::DoctorProjectInvalid
    );
    fs::remove_dir_all(&folder).ok();
}

#[test]
fn a_project_nested_too_deep_could_not_check() {
    let folder = scratch("deep-project");
    let depth = 200_000;
    fs::write(
        folder.join("app/Notes.xcodeproj/project.pbxproj"),
        format!("{}{}", "(".repeat(depth), ")".repeat(depth)),
    )
    .ok();

    assert_eq!(
        error_code(&folder.join("app")),
        ErrorCode::DoctorProjectInvalid
    );
    fs::remove_dir_all(&folder).ok();
}
