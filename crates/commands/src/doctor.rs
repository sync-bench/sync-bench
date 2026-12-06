use std::path::PathBuf;

use sync_bench_kit::{Error, Report};

#[derive(Debug, Clone)]
pub struct Doctor {
    /// The folder holding the app's `.xcodeproj`, XcodeGen `project.yml` or Tuist `Project.swift`,
    /// or that file itself.
    pub path: PathBuf,
}

pub fn doctor(input: &Doctor) -> Result<Report, Error> {
    project_doctor::doctor(&input.path)
}

#[cfg(test)]
mod tests {
    use expect_test::{ExpectFile, expect_file};
    use sync_bench_kit::ExitCode;

    use super::{Doctor, doctor};

    fn assert_golden(fixture: &str, exit_code: ExitCode, text: ExpectFile, json: ExpectFile) {
        let input = Doctor {
            path: format!("../project-doctor/fixtures/{fixture}").into(),
        };

        match doctor(&input) {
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
    fn every_missing_piece_fails_once() {
        assert_golden(
            "broken",
            ExitCode::Findings,
            expect_file!["../../project-doctor/fixtures/broken.doctor.txt"],
            expect_file!["../../project-doctor/fixtures/broken.doctor.json"],
        );
    }

    #[test]
    fn a_release_build_set_up_for_sync_passes() {
        assert_golden(
            "clean",
            ExitCode::Clean,
            expect_file!["../../project-doctor/fixtures/clean.doctor.txt"],
            expect_file!["../../project-doctor/fixtures/clean.doctor.json"],
        );
    }

    #[test]
    fn a_project_without_icloud_fails() {
        assert_golden(
            "no-icloud",
            ExitCode::Findings,
            expect_file!["../../project-doctor/fixtures/no-icloud.doctor.txt"],
            expect_file!["../../project-doctor/fixtures/no-icloud.doctor.json"],
        );
    }

    #[test]
    fn an_xcodegen_spec_is_read_over_the_project_generated_beside_it() {
        assert_golden(
            "xcodegen",
            ExitCode::Findings,
            expect_file!["../../project-doctor/fixtures/xcodegen.doctor.txt"],
            expect_file!["../../project-doctor/fixtures/xcodegen.doctor.json"],
        );
    }

    #[test]
    fn a_tuist_manifest_set_up_for_sync_passes() {
        assert_golden(
            "tuist",
            ExitCode::Clean,
            expect_file!["../../project-doctor/fixtures/tuist.doctor.txt"],
            expect_file!["../../project-doctor/fixtures/tuist.doctor.json"],
        );
    }

    #[test]
    fn a_folder_without_a_project_could_not_check() {
        assert_golden(
            "no-icloud/App",
            ExitCode::CouldNotCheck,
            expect_file!["../../project-doctor/fixtures/no-project.doctor.txt"],
            expect_file!["../../project-doctor/fixtures/no-project.doctor.json"],
        );
    }
}
