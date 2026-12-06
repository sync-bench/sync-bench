use std::fmt;

use serde_json::json;

use crate::report::clean;
use crate::{ExitCode, SCHEMA_VERSION};

/// Declares the enum and its `ALL` list from one table, so a code can't be added without the
/// catalogue test and the CLI reference seeing it.
macro_rules! error_codes {
    ($($variant:ident => $code:literal {
        what: $what:literal,
        why: $why:literal,
        next: $next:literal $(,)?
    })+) => {
        /// Every way a command can fail to check, each with what failed, why and what to do next.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum ErrorCode {
            $($variant,)+
        }

        impl ErrorCode {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            /// Stable across releases, so scripts and agents can branch on it.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $code,)+
                }
            }

            pub fn what(self) -> &'static str {
                match self {
                    $(Self::$variant => $what,)+
                }
            }

            pub fn why(self) -> &'static str {
                match self {
                    $(Self::$variant => $why,)+
                }
            }

            pub fn next(self) -> &'static str {
                match self {
                    $(Self::$variant => $next,)+
                }
            }
        }
    };
}

error_codes! {
    SchemaFileUnreadable => "schema.file-unreadable" {
        what: "Couldn't read the schema file",
        why: "The file is missing, or this user can't open it.",
        next: "Check the path, and that the file exists and is readable.",
    }
    SchemaFileInvalid => "schema.file-invalid" {
        what: "Couldn't parse the schema file",
        why: "It isn't in the format `xcrun cktool export-schema` writes.",
        next: "Export the schema again with `xcrun cktool export-schema` and pass that file.",
    }
    CktoolMissing => "cktool.missing" {
        what: "Couldn't run cktool",
        why: "`xcrun cktool` wasn't found. It comes with Xcode, so it runs only on a Mac.",
        next: "Install Xcode, or pass schema files with `--app` and `--production` instead.",
    }
    CktoolUnauthorized => "cktool.unauthorized" {
        what: "cktool was refused by CloudKit",
        why: "The management token is missing or expired, or the container isn't on the team named. CloudKit gives the same answer for all three.",
        next: "Check `--container` and `--team`, then set SYNC_BENCH_CKTOOL_TOKEN to a CloudKit management token for that team, or save one with `xcrun cktool save-token`.",
    }
    CktoolFailed => "cktool.failed" {
        what: "cktool failed",
        why: "cktool exited with an error CloudKit gave no reason for.",
        next: "Check the container ID is right and belongs to your team, then run the check again.",
    }
    CktoolExportInvalid => "cktool.export-invalid" {
        what: "Couldn't parse cktool's export",
        why: "cktool printed a schema in a form this version of sync-bench can't read.",
        next: "Save the export with `xcrun cktool export-schema --output-file` and pass it with `--production`, or update sync-bench.",
    }
    BuildUnreadable => "build.unreadable" {
        what: "Couldn't read the app build",
        why: "The path isn't an .xcarchive or an .app, or the app's Info.plist or executable is missing.",
        next: "Pass the .xcarchive that `xcodebuild archive` wrote, or the .app inside it.",
    }
    BuildEntitlementsMissing => "build.entitlements-missing" {
        what: "Couldn't find the build's entitlements",
        why: "The app's executable carries no signed entitlements, which means it wasn't signed.",
        next: "Pass the build after Xcode has signed it: the archive you export and upload.",
    }
    LintPathUnreadable => "lint.path-unreadable" {
        what: "Couldn't read the app's source",
        why: "The path is missing, or a file or folder in it can't be opened by this user.",
        next: "Pass the folder holding the app's Swift files or its .xcdatamodeld, and check it's readable.",
    }
    LintModelInvalid => "lint.model-invalid" {
        what: "Couldn't parse the Core Data model",
        why: "Its contents file isn't the XML Xcode's model editor writes, or its current version isn't named.",
        next: "Open the model in Xcode and save it, then lint it again.",
    }
    DoctorPathUnreadable => "doctor.path-unreadable" {
        what: "Couldn't read the app's project",
        why: "The path is missing, or a file or folder in it can't be opened by this user.",
        next: "Pass the folder holding the app's .xcodeproj, project.yml or Project.swift, and check it's readable.",
    }
    DoctorNoProject => "doctor.no-project" {
        what: "Found no Xcode project",
        why: "There's no .xcodeproj, XcodeGen project.yml or Tuist Project.swift in the path, outside hidden folders, build output and dependencies.",
        next: "Pass the folder holding the app's project, or the project file itself.",
    }
    DoctorProjectInvalid => "doctor.project-invalid" {
        what: "Couldn't parse the app's project",
        why: "Its project.pbxproj is missing or isn't in the form Xcode writes, or its project.yml isn't YAML, or its Project.swift builds its targets in code rather than writing them out.",
        next: "Open the project in Xcode and let it save, or generate it and pass the .xcodeproj, then run doctor again.",
    }
    DoctorFileUnreadable => "doctor.file-unreadable" {
        what: "Couldn't read a file the project names",
        why: "An entitlements file or Info.plist a target's Release configuration names is missing, or isn't a property list.",
        next: "Check the target's Code Signing Entitlements and Info.plist File build settings point at files that exist.",
    }
    InitFileFailed => "init.file-failed" {
        what: "Couldn't write the setup files",
        why: "A file or folder init reads or writes in the repository can't be opened by this user.",
        next: "Check the repository is writable, or run init with --dry-run to see each file it would write.",
    }
    InitSymlink => "init.symlink" {
        what: "Refused to write through a symbolic link",
        why: "Init writes only inside the repository, and this path, or a folder on the way to it, is a link that leads out of it or to nothing.",
        next: "Replace the link with the file or folder itself, or delete it, then run init again.",
    }
    RecordingUnreadable => "recording.unreadable" {
        what: "Couldn't read the recording",
        why: "The file is missing, or this user can't open it.",
        next: "Pass the .jsonl file the probe wrote for a scenario, and check it's readable.",
    }
    RecordingInvalid => "recording.invalid" {
        what: "Couldn't parse the recording",
        why: "A line isn't an event in the probe's recording format, or is in a format version this sync-bench doesn't read.",
        next: "Pass a file the probe wrote, unedited, or update sync-bench if the probe is newer.",
    }
    LabSwiftMissing => "lab.swift-missing" {
        what: "Couldn't run the tests",
        why: "`swift`, or `xcodebuild` when a scheme is given, wasn't found. `xcodebuild` comes with Xcode, and `swift` with Xcode or a Swift toolchain from swift.org.",
        next: "Install Xcode, or a Swift toolchain for a Swift package, then run the lab again.",
    }
    LabTestsFailed => "lab.tests-failed" {
        what: "The app's tests failed before any lab case did",
        why: "`swift test` or `xcodebuild test` exited with an error and no case failed: the app didn't build, the path, scheme or destination was wrong, a case name or seed wasn't one the lab runs, or another of its tests failed.",
        next: "Read the cause, the end of what the tests printed, fix what it reports, then run the lab again.",
    }
    LabNothingRan => "lab.nothing-ran" {
        what: "No lab case ran",
        why: "The tests passed, but none of them ran a case from SyncBenchLab's catalogue.",
        next: "Add a test that runs each case, `@Test(arguments: Catalogue.runnable)` calling the case's `run(_:seed:)` for each of `Catalogue.seeds(_:)`, then run the lab again.",
    }
    LabResultsUnreadable => "lab.results-unreadable" {
        what: "Couldn't read the lab's results",
        why: "The results file in the temporary folder couldn't be made or read, or a line SyncBenchLab wrote isn't in the form this sync-bench reads.",
        next: "Use the same release of sync-bench and SyncBenchLab, and check the temporary folder is writable, then run the lab again.",
    }
    ExplainUnknownError => "explain.unknown-error" {
        what: "Found no CloudKit error or lint or doctor rule by that code or name",
        why: "It isn't one of CKError.Code's numbers or case names, or the code of a finding lint or doctor prints.",
        next: "Pass the number from the error, such as 25 from \"(25/2035)\", its name, such as quotaExceeded, or a finding's code, such as lint.unique-constraint. Every error is at https://syncbench.dev/errors and every rule at https://syncbench.dev/rules.",
    }
}

/// A command that couldn't check. `subject` names what it was acting on, a path or a container
/// ID, and never anything a user wrote.
#[derive(Debug)]
pub struct Error {
    pub code: ErrorCode,
    pub subject: String,
    pub cause: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl Error {
    pub fn new(code: ErrorCode, subject: impl Into<String>) -> Self {
        Self {
            code,
            subject: subject.into(),
            cause: None,
        }
    }

    pub fn with_cause(
        mut self,
        cause: impl Into<Box<dyn std::error::Error + Send + Sync>>,
    ) -> Self {
        self.cause = Some(cause.into());
        self
    }

    pub fn exit_code(&self) -> ExitCode {
        ExitCode::CouldNotCheck
    }

    pub fn to_text(&self) -> String {
        let cause = self
            .cause
            .as_ref()
            .map(|cause| {
                let lines: Vec<String> = cause.to_string().lines().map(clean).collect();
                format!("\n  Cause: {}", lines.join("\n    "))
            })
            .unwrap_or_default();

        format!(
            "error[{}]: {}\n  {}{cause}\n  Next: {}\n",
            self.code.as_str(),
            clean(&self.what_failed()),
            self.code.why(),
            self.code.next()
        )
    }

    /// One line, so Xcode's issue navigator shows the whole of it as a build error.
    pub fn to_xcode(&self) -> String {
        format!("error: {}\n", self.one_line())
    }

    /// The text for the log, then one annotation, so the pull request says the check didn't run
    /// rather than showing nothing.
    pub fn to_github(&self) -> String {
        let title = ("title", "sync-bench couldn't check".to_owned());
        let annotation = crate::report::github_annotation("error", &[title], &self.one_line());

        format!("{}{annotation}\n", self.to_text())
    }

    fn one_line(&self) -> String {
        let cause = self
            .cause
            .as_ref()
            .map(|cause| format!(" Cause: {}.", clean(&cause.to_string())))
            .unwrap_or_default();

        format!(
            "{}. {}{cause} Next: {} [{}]",
            clean(&self.what_failed()),
            self.code.why(),
            self.code.next(),
            self.code.as_str()
        )
    }

    pub fn to_json(&self) -> String {
        let cause = self.cause.as_ref().map(ToString::to_string);
        let document = json!({
            "schemaVersion": SCHEMA_VERSION,
            "error": {
                "code": self.code.as_str(),
                "what": self.what_failed(),
                "why": self.code.why(),
                "cause": cause,
                "next": self.code.next(),
            },
        });

        format!("{document:#}\n")
    }

    fn what_failed(&self) -> String {
        format!("{}: {}", self.code.what(), self.subject)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({})", self.what_failed(), self.code.as_str())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_deref()
            .map(|cause| cause as &(dyn std::error::Error + 'static))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{Error, ErrorCode};
    use expect_test::expect;

    #[test]
    fn every_error_code_says_what_failed_why_and_what_to_do_next() {
        let mut seen = HashSet::new();

        for &code in ErrorCode::ALL {
            let name = code.as_str();
            let is_dotted_kebab = name.split_once('.').is_some_and(|(area, rest)| {
                [area, rest].iter().all(|part| {
                    !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                })
            });

            assert!(is_dotted_kebab, "{name} isn't area.kebab-case");
            assert!(seen.insert(name), "{name} is used twice");
            assert!(!code.what().is_empty(), "{name} doesn't say what failed");
            assert!(
                !code.what().ends_with('.'),
                "{name}'s what is followed by its subject"
            );
            assert!(code.why().ends_with('.'), "{name}'s why isn't a sentence");
            assert!(
                code.next().ends_with('.'),
                "{name}'s next step isn't a sentence"
            );
            assert_ne!(
                code.why(),
                code.next(),
                "{name} repeats its why as its next step"
            );
        }
    }

    fn unreadable() -> Error {
        let cause = std::io::Error::from(std::io::ErrorKind::NotFound);

        Error::new(ErrorCode::SchemaFileUnreadable, "schema/production.ckdb").with_cause(cause)
    }

    #[test]
    fn renders_as_sentences() {
        expect![[r#"
            error[schema.file-unreadable]: Couldn't read the schema file: schema/production.ckdb
              The file is missing, or this user can't open it.
              Cause: entity not found
              Next: Check the path, and that the file exists and is readable.
        "#]]
        .assert_eq(&unreadable().to_text());
    }

    #[test]
    fn renders_as_versioned_json() {
        expect![[r#"
            {
              "error": {
                "cause": "entity not found",
                "code": "schema.file-unreadable",
                "next": "Check the path, and that the file exists and is readable.",
                "what": "Couldn't read the schema file: schema/production.ckdb",
                "why": "The file is missing, or this user can't open it."
              },
              "schemaVersion": 1
            }
        "#]]
        .assert_eq(&unreadable().to_json());
    }

    #[test]
    fn keeps_its_cause() {
        let error = unreadable();

        assert!(std::error::Error::source(&error).is_some());
    }
}
