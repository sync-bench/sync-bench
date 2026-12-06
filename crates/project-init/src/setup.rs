use std::path::PathBuf;

use serde_json::{Value, json};
use sync_bench_kit::{ExitCode, Report, SCHEMA_VERSION};

/// What init did, or would do, to one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Write,
    /// The section was added to the end of a file the app already had.
    Append,
    /// The file exists, and only `force` replaces it.
    Keep,
    /// The file already has a Sync Bench section, which `force` leaves alone too.
    KeepSection,
}

impl Action {
    fn as_str(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Append => "append",
            Self::Keep => "keep",
            Self::KeepSection => "keep-section",
        }
    }

    fn to_text(self, path: &str, dry_run: bool) -> String {
        match (self, dry_run) {
            (Self::Write, false) => format!("wrote {path}"),
            (Self::Write, true) => format!("would write {path}"),
            (Self::Append, false) => format!("added a Sync Bench section to {path}"),
            (Self::Append, true) => format!("would add a Sync Bench section to {path}"),
            (Self::Keep, _) => format!("kept {path}, which exists: --force replaces it"),
            (Self::KeepSection, _) => {
                format!("kept {path}, which already has a Sync Bench section")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Relative to the repository's root.
    pub path: &'static str,
    pub action: Action,
}

/// The files init wrote or kept, what's left for the developer to do, and doctor's report on the
/// project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    pub path: PathBuf,
    pub dry_run: bool,
    pub outcomes: Vec<Outcome>,
    /// Each a sentence: a step init can't take, like adding a secret.
    pub next: Vec<String>,
    pub doctor: Report,
}

impl Setup {
    /// Doctor's, since a setup whose project can't sync isn't done.
    pub fn exit_code(&self) -> ExitCode {
        self.doctor.exit_code()
    }

    pub fn to_text(&self) -> String {
        let mut text = self.summary();

        text.push_str("\n\n");
        for outcome in &self.outcomes {
            text.push_str(&format!(
                "  {}\n",
                outcome.action.to_text(outcome.path, self.dry_run)
            ));
        }

        if !self.next.is_empty() {
            text.push_str("\nNext:\n");
            for step in &self.next {
                text.push_str(&format!("  - {step}\n"));
            }
        }

        text.push_str("\nDoctor: ");
        text.push_str(&self.doctor.to_text());
        text
    }

    pub fn to_json(&self) -> String {
        let files: Vec<Value> = self
            .outcomes
            .iter()
            .map(|outcome| json!({ "path": outcome.path, "action": outcome.action.as_str() }))
            .collect();
        let document = json!({
            "schemaVersion": SCHEMA_VERSION,
            "summary": self.summary(),
            "dryRun": self.dry_run,
            "files": files,
            "next": self.next,
            "doctor": self.doctor.to_value(),
        });

        format!("{document:#}\n")
    }

    fn summary(&self) -> String {
        let changed = self
            .outcomes
            .iter()
            .filter(|outcome| matches!(outcome.action, Action::Write | Action::Append))
            .count();
        let files = if changed == 1 { "file" } else { "files" };
        let verb = if self.dry_run {
            "Would set up"
        } else {
            "Set up"
        };

        format!(
            "{verb} {changed} {files} for Sync Bench in {}.",
            self.path.display()
        )
    }
}
