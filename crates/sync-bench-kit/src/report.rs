use std::path::PathBuf;

use serde_json::{Value, json};

use crate::{ExitCode, SCHEMA_VERSION, rules};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// A save will fail on a user's device. Fails the build.
    Error,
    /// Worth knowing, and fails nothing.
    Note,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Note => "note",
        }
    }
}

/// One thing wrong, written for the developer who has to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Stable across releases, so CI can allow or count it: `schema.field-missing-in-production`.
    pub code: &'static str,
    pub severity: Severity,
    /// What's wrong, in one sentence.
    pub what: String,
    /// What it breaks on a user's device, in one sentence.
    pub breaks: String,
    /// What to do about it, in one sentence.
    pub fix: String,
    /// Apple's name for the thing, where the developer would search Apple's docs for it.
    pub apple_term: Option<&'static str>,
    /// The file the fix goes in, when there is one.
    pub location: Option<Location>,
}

/// Where in the app's files a finding is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// Relative to the path the command was given, which is how a person reads it.
    pub shown: String,
    /// Where the file is on disk, for a tool that opens it.
    pub path: PathBuf,
    pub line: Option<usize>,
}

impl Location {
    fn place(&self, file: &str) -> String {
        match self.line {
            Some(line) => format!("{file}:{line}"),
            None => file.to_owned(),
        }
    }

    /// The path as given is the best left when the working directory can't be read, and Xcode
    /// still lists a finding with a relative path, only without the jump to its line.
    fn absolute_place(&self) -> String {
        let path = std::path::absolute(&self.path).unwrap_or_else(|_| self.path.clone());

        self.place(&path.display().to_string())
    }

    /// GitHub places an annotation only from a path relative to the repository's root, which is
    /// the working directory of every step unless the workflow changes it.
    fn path_from_working_directory(&self) -> String {
        let absolute = std::path::absolute(&self.path).unwrap_or_else(|_| self.path.clone());
        let working_directory = std::env::current_dir().unwrap_or_default();
        let relative = absolute
            .strip_prefix(&working_directory)
            .unwrap_or(&self.path);

        relative.display().to_string()
    }
}

/// Text from the app's files, like a model's name or a file name, with every control character
/// written out as `\u{..}`. A pull request controls those files, so a newline in one could start a
/// line that GitHub runs as a workflow command, and an escape sequence could rewrite what a
/// terminal shows.
pub fn clean(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_control() {
            cleaned.push_str(&format!("\\u{{{:x}}}", u32::from(character)));
        } else {
            cleaned.push(character);
        }
    }

    cleaned
}

/// Each line of `text` cleaned on its own, for text the CLI itself breaks into lines.
fn clean_lines(text: &str) -> String {
    text.split('\n').map(clean).collect::<Vec<_>>().join("\n")
}

/// GitHub reads `%`, carriage returns and newlines as markup in a workflow command's message, and
/// also `:` and `,` in its properties.
fn escape_github_message(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn escape_github_property(text: &str) -> String {
    escape_github_message(text)
        .replace(':', "%3A")
        .replace(',', "%2C")
}

/// One GitHub Actions workflow command, which GitHub turns into an annotation on the pull request.
pub(crate) fn github_annotation(
    level: &str,
    properties: &[(&str, String)],
    message: &str,
) -> String {
    let properties: Vec<String> = properties
        .iter()
        .map(|(name, value)| format!("{name}={}", escape_github_property(value)))
        .collect();

    format!(
        "::{level} {}::{}",
        properties.join(","),
        escape_github_message(message)
    )
}

impl Finding {
    pub fn to_text(&self) -> String {
        let apple_term = self
            .apple_term
            .map(|term| format!("\n  Apple calls this: {term}"))
            .unwrap_or_default();
        let page = self
            .page()
            .map(|url| format!("\n  More: {url}"))
            .unwrap_or_default();

        format!(
            "{}[{}]: {}\n  {}\n  Fix: {}{apple_term}{page}",
            self.severity.as_str(),
            self.code,
            clean(&self.what_with_place()),
            clean(&self.breaks),
            clean(&self.fix)
        )
    }

    /// The site's page for the rule the finding breaks, when the rule has one.
    pub fn page(&self) -> Option<String> {
        rules::find(self.code).map(rules::Rule::page_url)
    }

    /// One line Xcode's issue navigator reads. Its path is absolute because Xcode opens the file
    /// from it, and `warning:` because Xcode shows that as an issue that fails nothing, which is
    /// what a note is.
    fn to_xcode(&self) -> String {
        let label = match self.severity {
            Severity::Error => "error",
            Severity::Note => "warning",
        };
        let place = self
            .location
            .as_ref()
            .map(|location| format!("{}: ", location.absolute_place()))
            .unwrap_or_default();

        format!(
            "{}{label}: {} {} Fix: {} [{}]",
            clean(&place),
            clean(&self.what),
            clean(&self.breaks),
            clean(&self.fix),
            self.code
        )
    }

    /// A note is a notice, which GitHub shows without marking the check as failed.
    fn to_github(&self) -> String {
        let level = match self.severity {
            Severity::Error => "error",
            Severity::Note => "notice",
        };
        let mut properties = vec![("title", format!("sync-bench {}", self.code))];
        if let Some(location) = &self.location {
            properties.push(("file", location.path_from_working_directory()));
            if let Some(line) = location.line {
                properties.push(("line", line.to_string()));
            }
        }

        let page = self
            .page()
            .map(|url| format!("\nMore: {url}"))
            .unwrap_or_default();
        let message = format!(
            "{}\n{}\nFix: {}{page}",
            clean(&self.what),
            clean(&self.breaks),
            clean(&self.fix)
        );

        github_annotation(level, &properties, &message)
    }

    fn what_with_place(&self) -> String {
        match &self.location {
            Some(location) => format!("{}: {}", location.place(&location.shown), self.what),
            None => self.what.clone(),
        }
    }

    fn to_json(&self) -> Value {
        let location = self.location.as_ref();

        json!({
            "code": self.code,
            "severity": self.severity.as_str(),
            "what": self.what_with_place(),
            "breaks": self.breaks,
            "fix": self.fix,
            "appleTerm": self.apple_term,
            "file": location.map(|location| &location.shown),
            "line": location.and_then(|location| location.line),
            "page": self.page(),
        })
    }
}

/// What a command found: its findings, and one sentence summing them up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub summary: String,
    pub findings: Vec<Finding>,
}

impl Report {
    pub fn exit_code(&self) -> ExitCode {
        let has_error = self
            .findings
            .iter()
            .any(|finding| finding.severity == Severity::Error);

        if has_error {
            ExitCode::Findings
        } else {
            ExitCode::Clean
        }
    }

    pub fn to_text(&self) -> String {
        let mut text = clean_lines(&self.summary);
        for finding in &self.findings {
            text.push_str("\n\n");
            text.push_str(&finding.to_text());
        }

        text.push('\n');
        text
    }

    /// For a Run Script build phase. The summary is its own line, which Xcode leaves in the build
    /// log without raising an issue for it.
    pub fn to_xcode(&self) -> String {
        let mut text = clean_lines(&self.summary);
        for finding in &self.findings {
            text.push('\n');
            text.push_str(&finding.to_xcode());
        }

        text.push('\n');
        text
    }

    /// For a GitHub Actions step: the text report for the log, then an annotation per finding, so
    /// each shows on the line it names in the pull request's diff. Only the annotations start with
    /// `::`, which is how GitHub and the Action tell them from the report.
    pub fn to_github(&self) -> String {
        let mut text = String::new();
        for line in self.to_text().lines() {
            if line.starts_with("::") {
                text.push(' ');
            }
            text.push_str(line);
            text.push('\n');
        }
        for finding in &self.findings {
            text.push_str(&finding.to_github());
            text.push('\n');
        }

        text
    }

    pub fn to_json(&self) -> String {
        let mut document = self.to_value();
        document["schemaVersion"] = SCHEMA_VERSION.into();

        format!("{document:#}\n")
    }

    /// The summary and findings, for a command whose own JSON holds this report inside it.
    pub fn to_value(&self) -> Value {
        let findings: Vec<Value> = self.findings.iter().map(Finding::to_json).collect();

        json!({
            "summary": self.summary,
            "findings": findings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Finding, Location, Report, Severity};
    use crate::ExitCode;
    use expect_test::expect;

    fn finding(severity: Severity) -> Finding {
        Finding {
            code: "schema.field-missing-in-production",
            severity,
            what: "Production has no field `body` on `Note`.".into(),
            breaks: "Every save of a note fails on a user's device.".into(),
            fix: "Deploy the schema to Production in the CloudKit Console.".into(),
            apple_term: Some("Deploy Schema Changes"),
            location: None,
        }
    }

    fn report(findings: Vec<Finding>) -> Report {
        Report {
            summary: "Production lacks one field the app saves.".into(),
            findings,
        }
    }

    #[test]
    fn notes_alone_exit_clean() {
        assert_eq!(report(vec![]).exit_code(), ExitCode::Clean);
        assert_eq!(
            report(vec![finding(Severity::Note)]).exit_code(),
            ExitCode::Clean
        );
    }

    #[test]
    fn any_error_finding_fails_the_exit_code() {
        let findings = vec![finding(Severity::Note), finding(Severity::Error)];

        assert_eq!(report(findings).exit_code(), ExitCode::Findings);
    }

    #[test]
    fn renders_as_sentences() {
        let text = report(vec![finding(Severity::Error)]).to_text();

        expect![[r#"
            Production lacks one field the app saves.

            error[schema.field-missing-in-production]: Production has no field `body` on `Note`.
              Every save of a note fails on a user's device.
              Fix: Deploy the schema to Production in the CloudKit Console.
              Apple calls this: Deploy Schema Changes
        "#]]
        .assert_eq(&text);
    }

    #[test]
    fn renders_for_xcode_one_line_per_finding_with_notes_as_warnings() {
        let located = Finding {
            location: Some(Location {
                shown: "Models/Note.swift".into(),
                path: "/app/Models/Note.swift".into(),
                line: Some(12),
            }),
            ..finding(Severity::Error)
        };
        let text = report(vec![located, finding(Severity::Note)]).to_xcode();

        expect![[r#"
            Production lacks one field the app saves.
            /app/Models/Note.swift:12: error: Production has no field `body` on `Note`. Every save of a note fails on a user's device. Fix: Deploy the schema to Production in the CloudKit Console. [schema.field-missing-in-production]
            warning: Production has no field `body` on `Note`. Every save of a note fails on a user's device. Fix: Deploy the schema to Production in the CloudKit Console. [schema.field-missing-in-production]
        "#]]
        .assert_eq(&text);
    }

    #[test]
    fn renders_for_github_with_an_annotation_per_finding_on_its_line() {
        let located = Finding {
            location: Some(Location {
                shown: "Note.swift".into(),
                path: "App/Models/Note.swift".into(),
                line: Some(12),
            }),
            what: "Field `body`, on `Note`: has no default, 100% required.".into(),
            ..finding(Severity::Error)
        };
        let text = report(vec![located, finding(Severity::Note)]).to_github();

        expect![[r#"
            Production lacks one field the app saves.

            error[schema.field-missing-in-production]: Note.swift:12: Field `body`, on `Note`: has no default, 100% required.
              Every save of a note fails on a user's device.
              Fix: Deploy the schema to Production in the CloudKit Console.
              Apple calls this: Deploy Schema Changes

            note[schema.field-missing-in-production]: Production has no field `body` on `Note`.
              Every save of a note fails on a user's device.
              Fix: Deploy the schema to Production in the CloudKit Console.
              Apple calls this: Deploy Schema Changes
            ::error title=sync-bench schema.field-missing-in-production,file=App/Models/Note.swift,line=12::Field `body`, on `Note`: has no default, 100%25 required.%0AEvery save of a note fails on a user's device.%0AFix: Deploy the schema to Production in the CloudKit Console.
            ::notice title=sync-bench schema.field-missing-in-production::Production has no field `body` on `Note`.%0AEvery save of a note fails on a user's device.%0AFix: Deploy the schema to Production in the CloudKit Console.
        "#]]
        .assert_eq(&text);
    }

    /// A name from the app's files that tries to start its own line: a workflow command that
    /// would fake an annotation and switch off the real ones, and a terminal escape.
    fn hostile() -> Finding {
        Finding {
            location: Some(Location {
                shown: "X\n::stop-commands::off\u{1b}[2K.swift".into(),
                path: "X.swift".into(),
                line: Some(1),
            }),
            what: "Entity `Note\r::error::faked` has a unique constraint.".into(),
            ..finding(Severity::Error)
        }
    }

    #[test]
    fn text_from_the_app_never_starts_a_line_or_reaches_the_terminal_raw() {
        let report = Report {
            summary: "::warning::from the summary".into(),
            findings: vec![hostile()],
        };

        for output in [report.to_text(), report.to_xcode(), report.to_github()] {
            assert!(!output.contains('\u{1b}'), "{output}");
            assert!(!output.contains('\r'), "{output}");
        }

        let github = report.to_github();
        let commands: Vec<&str> = github
            .lines()
            .filter(|line| line.starts_with("::"))
            .collect();
        assert_eq!(commands.len(), 1, "{github}");
        assert!(commands[0].starts_with("::error title="), "{github}");
        assert!(
            github.contains("X\\u{a}::stop-commands::off\\u{1b}[2K.swift"),
            "{github}"
        );
    }

    #[test]
    fn renders_as_versioned_json() {
        let json = report(vec![finding(Severity::Error)]).to_json();

        expect![[r#"
            {
              "findings": [
                {
                  "appleTerm": "Deploy Schema Changes",
                  "breaks": "Every save of a note fails on a user's device.",
                  "code": "schema.field-missing-in-production",
                  "file": null,
                  "fix": "Deploy the schema to Production in the CloudKit Console.",
                  "line": null,
                  "page": null,
                  "severity": "error",
                  "what": "Production has no field `body` on `Note`."
                }
              ],
              "schemaVersion": 1,
              "summary": "Production lacks one field the app saves."
            }
        "#]]
        .assert_eq(&json);
    }
}
