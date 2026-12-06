use std::path::PathBuf;

use sync_bench_kit::{Error, Report};

#[derive(Debug, Clone)]
pub struct Lint {
    /// The app's source folder, or one Swift file or Core Data model.
    pub path: PathBuf,
}

pub fn lint(input: &Lint) -> Result<Report, Error> {
    model_lint::lint(&input.path)
}

#[cfg(test)]
mod tests {
    use expect_test::{ExpectFile, expect_file};
    use sync_bench_kit::ExitCode;

    use super::{Lint, lint};

    fn assert_golden(fixture: &str, exit_code: ExitCode, text: ExpectFile, json: ExpectFile) {
        let input = Lint {
            path: format!("../model-lint/fixtures/{fixture}").into(),
        };

        match lint(&input) {
            Ok(report) => {
                assert_eq!(report.exit_code(), exit_code);
                text.assert_eq(&report.to_text());
                json.assert_eq(&report.to_json());
            }
            Err(error) => {
                assert_eq!(error.exit_code(), exit_code);
                text.assert_eq(&error.to_text());
                json.assert_eq(&error.to_json());
            }
        }
    }

    #[test]
    fn every_rule_broken_once_fails() {
        assert_golden(
            "broken",
            ExitCode::Findings,
            expect_file!["../../model-lint/fixtures/broken.lint.txt"],
            expect_file!["../../model-lint/fixtures/broken.lint.json"],
        );
    }

    #[test]
    fn models_cloudkit_accepts_pass() {
        assert_golden(
            "clean",
            ExitCode::Clean,
            expect_file!["../../model-lint/fixtures/clean.lint.txt"],
            expect_file!["../../model-lint/fixtures/clean.lint.json"],
        );
    }

    #[test]
    fn models_the_app_never_syncs_are_skipped() {
        assert_golden(
            "not-synced",
            ExitCode::Clean,
            expect_file!["../../model-lint/fixtures/not-synced.lint.txt"],
            expect_file!["../../model-lint/fixtures/not-synced.lint.json"],
        );
    }

    #[test]
    fn a_missing_path_could_not_check() {
        assert_golden(
            "missing",
            ExitCode::CouldNotCheck,
            expect_file!["../../model-lint/fixtures/missing.lint.txt"],
            expect_file!["../../model-lint/fixtures/missing.lint.json"],
        );
    }
}
