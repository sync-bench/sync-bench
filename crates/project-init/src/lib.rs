//! Sets an app's repository up for Sync Bench in one command: the schema check's CI step for each
//! CI service the repository already uses, the agent skill, and a section in `AGENTS.md`, after
//! running doctor on the project. A file that exists is kept unless the caller forces it.
//!
//! Bitrise, CircleCI and GitLab keep a whole pipeline in one file the app already has, so init
//! writes only the shared script for them and names the job to add: replacing that file with the
//! recipe would drop the app's own jobs.

mod setup;

use std::fs;
use std::path::{Path, PathBuf};

use project_doctor::IcloudIds;
use sync_bench_kit::{Error, ErrorCode};

pub use setup::{Action, Outcome, Setup};

const ACTION_README: &str = include_str!("../../../actions/schema-check/README.md");
const CHECK_SCRIPT: &str = include_str!("../../../recipes/schema-check/check.sh");
const XCODE_CLOUD_SCRIPT: &str =
    include_str!("../../../recipes/schema-check/xcode-cloud/ci_post_xcodebuild.sh");
const SKILL: &str = include_str!("../../../skills/sync-bench/SKILL.md");

/// The container and team the Action's workflow is written with, replaced by the app's own when
/// its project names exactly one of each.
const EXAMPLE_CONTAINER: &str = "iCloud.com.example.app";
const EXAMPLE_TEAM: &str = "ABCDE12345";
/// The workflow's line naming the app's schema file ends with this. Init drops the line, since a
/// path that doesn't exist fails the check, and without it the check reads Development instead.
const EXAMPLE_APP_SCHEMA: &str = "App/Schema.ckdb";

const SKILL_PATH: &str = ".agents/skills/sync-bench/SKILL.md";
const AGENTS_PATH: &str = "AGENTS.md";
/// How init tells that an `AGENTS.md` already has the section: its first line.
const AGENTS_HEADING: &str = "## Sync Bench";
const WORKFLOW_PATH: &str = ".github/workflows/schema-check.yml";
const SHARED_SCRIPT_PATH: &str = "scripts/sync-bench-check.sh";
const SITE: &str = "https://syncbench.dev";

#[derive(Debug, Clone)]
pub struct Init {
    /// The repository's root folder, with the app's `.xcodeproj` somewhere inside it.
    pub path: PathBuf,
    /// Replace a file that exists. An `AGENTS.md` section that exists is kept even so, since it sits
    /// among the app's own instructions.
    pub force: bool,
    /// Say what would be written, and write nothing.
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CiService {
    GithubActions,
    XcodeCloud,
    Bitrise,
    CircleCi,
    GitLab,
}

impl CiService {
    const ALL: [Self; 5] = [
        Self::GithubActions,
        Self::XcodeCloud,
        Self::Bitrise,
        Self::CircleCi,
        Self::GitLab,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::GithubActions => "GitHub Actions",
            Self::XcodeCloud => "Xcode Cloud",
            Self::Bitrise => "Bitrise",
            Self::CircleCi => "CircleCI",
            Self::GitLab => "GitLab",
        }
    }

    /// The page on the site with this service's token setup, files and failure output.
    fn page(self) -> String {
        let slug = match self {
            Self::GithubActions => "github-actions",
            Self::XcodeCloud => "xcode-cloud",
            Self::Bitrise => "bitrise",
            Self::CircleCi => "circleci",
            Self::GitLab => "gitlab",
        };

        format!("{SITE}/ci/{slug}")
    }

    /// The file or folder whose presence says the repository uses this service.
    fn marker(self) -> &'static str {
        match self {
            Self::GithubActions => ".github",
            Self::XcodeCloud => "ci_scripts",
            Self::Bitrise => "bitrise.yml",
            Self::CircleCi => ".circleci/config.yml",
            Self::GitLab => ".gitlab-ci.yml",
        }
    }

    fn files(self, ids: &IcloudIds) -> Vec<Planned> {
        match self {
            Self::GithubActions => vec![Planned::file(WORKFLOW_PATH, workflow(ids), false)],
            Self::XcodeCloud => vec![
                Planned::file(
                    "ci_scripts/ci_post_xcodebuild.sh",
                    XCODE_CLOUD_SCRIPT.to_owned(),
                    true,
                ),
                Planned::file("ci_scripts/check.sh", CHECK_SCRIPT.to_owned(), true),
            ],
            Self::Bitrise | Self::CircleCi | Self::GitLab => {
                vec![Planned::file(
                    SHARED_SCRIPT_PATH,
                    CHECK_SCRIPT.to_owned(),
                    true,
                )]
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File {
        executable: bool,
    },
    /// Added to the end of the file, which may hold the app's own text.
    Section,
}

#[derive(Debug)]
struct Planned {
    path: &'static str,
    text: String,
    kind: Kind,
}

impl Planned {
    fn file(path: &'static str, text: String, executable: bool) -> Self {
        Self {
            path,
            text,
            kind: Kind::File { executable },
        }
    }
}

pub fn init(input: &Init) -> Result<Setup, Error> {
    let doctor = project_doctor::doctor(&input.path)?;
    let ids = project_doctor::icloud_ids(&input.path)?;
    let services: Vec<CiService> = CiService::ALL
        .into_iter()
        .filter(|service| input.path.join(service.marker()).exists())
        .collect();

    let mut planned: Vec<Planned> = services
        .iter()
        .flat_map(|service| service.files(&ids))
        .collect();
    planned.dedup_by_key(|file| file.path);
    planned.push(Planned::file(SKILL_PATH, SKILL.to_owned(), false));
    planned.push(Planned {
        path: AGENTS_PATH,
        text: agents_section(SKILL),
        kind: Kind::Section,
    });

    let mut outcomes = Vec::new();
    for file in &planned {
        let action = action(&input.path, file, input.force)?;

        if !input.dry_run {
            write(&input.path, file, action)?;
        }

        outcomes.push(Outcome {
            path: file.path,
            action,
        });
    }

    Ok(Setup {
        path: input.path.clone(),
        dry_run: input.dry_run,
        outcomes,
        next: next_steps(&services, &ids),
        doctor,
    })
}

fn action(root: &Path, file: &Planned, force: bool) -> Result<Action, Error> {
    let path = root.join(file.path);

    match file.kind {
        Kind::File { .. } => {
            let is_kept = path.exists() && !force;

            Ok(if is_kept { Action::Keep } else { Action::Write })
        }
        Kind::Section if !path.exists() => Ok(Action::Write),
        Kind::Section => {
            let existing = fs::read_to_string(&path).map_err(|cause| file_failed(&path, cause))?;
            let has_section = existing.lines().any(|line| line == AGENTS_HEADING);

            Ok(if has_section {
                Action::KeepSection
            } else {
                Action::Append
            })
        }
    }
}

fn write(root: &Path, file: &Planned, action: Action) -> Result<(), Error> {
    let path = root.join(file.path);

    match action {
        Action::Keep | Action::KeepSection => return Ok(()),
        Action::Write => {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|cause| file_failed(folder, cause))?;
            }

            fs::write(&path, &file.text).map_err(|cause| file_failed(&path, cause))?;
        }
        Action::Append => {
            let existing = fs::read_to_string(&path).map_err(|cause| file_failed(&path, cause))?;
            let separator = if existing.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };

            fs::write(&path, format!("{existing}{separator}{}", file.text))
                .map_err(|cause| file_failed(&path, cause))?;
        }
    }

    if file.kind == (Kind::File { executable: true }) {
        make_executable(&path)?;
    }

    Ok(())
}

fn make_executable(path: &Path) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|cause| file_failed(path, cause))
}

fn file_failed(path: &Path, cause: std::io::Error) -> Error {
    Error::new(ErrorCode::InitFileFailed, path.display().to_string()).with_cause(cause)
}

/// The workflow block from the Action's README, with the app's container and team where its
/// project names exactly one of each.
fn workflow(ids: &IcloudIds) -> String {
    let mut workflow: String = action_workflow()
        .lines()
        .filter(|line| !line.ends_with(EXAMPLE_APP_SCHEMA))
        .flat_map(|line| [line, "\n"])
        .collect();

    if let Some(container) = only(&ids.containers) {
        workflow = workflow.replace(EXAMPLE_CONTAINER, container);
    }

    if let Some(team) = only(&ids.teams) {
        workflow = workflow.replace(EXAMPLE_TEAM, team);
    }

    workflow
}

/// The README's ```yaml block that names a container, which is the workflow running every check.
fn action_workflow() -> &'static str {
    ACTION_README
        .split("```yaml\n")
        .skip(1)
        .filter_map(|rest| rest.split_once("```").map(|(block, _)| block))
        .find(|block| block.contains(EXAMPLE_CONTAINER))
        .unwrap_or("")
}

fn only(values: &std::collections::BTreeSet<String>) -> Option<&str> {
    let mut values = values.iter();

    match (values.next(), values.next()) {
        (Some(value), None) => Some(value),
        _ => None,
    }
}

/// The skill as a section of a project's `AGENTS.md`, for agents that read only that: the
/// frontmatter goes, and every heading drops a level so the skill's title nests under the
/// project's own. The site serves the same section from the golden file this is held to.
fn agents_section(skill: &str) -> String {
    let body = skill
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map_or(skill, |(_, body)| body)
        .trim_start_matches('\n');

    let mut in_fence = false;
    let mut section = String::new();
    for line in body.lines() {
        if line.starts_with("```") {
            in_fence = !in_fence;
        }

        let is_heading = !in_fence && line.starts_with('#');
        if is_heading {
            section.push('#');
        }

        section.push_str(line);
        section.push('\n');
    }

    section
}

fn next_steps(services: &[CiService], ids: &IcloudIds) -> Vec<String> {
    let mut next = Vec::new();

    if services.is_empty() {
        next.push(format!(
            "Found no CI setup to add the schema check to. Pick a service at {SITE}/ci, then run init again."
        ));
    }

    for &service in services {
        if matches!(
            service,
            CiService::Bitrise | CiService::CircleCi | CiService::GitLab
        ) {
            next.push(format!(
                "Add the schema check's job to {}, from {}.",
                service.marker(),
                service.page()
            ));
        }

        next.push(format!(
            "Add a CloudKit management token to the secrets in {}, as {} shows.",
            service.name(),
            service.page()
        ));
    }

    if services.contains(&CiService::GithubActions) {
        if only(&ids.containers).is_none() {
            next.push(format!(
                "Replace {EXAMPLE_CONTAINER} in {WORKFLOW_PATH} with the app's iCloud container."
            ));
        }

        if only(&ids.teams).is_none() {
            next.push(format!(
                "Replace {EXAMPLE_TEAM} in {WORKFLOW_PATH} with the container's Apple Developer team ID."
            ));
        }

        next.push(format!(
            "If the app ships a CloudKit schema file, name it as `app` in {WORKFLOW_PATH}, so the check reads it rather than Development."
        ));
    }

    next
}

#[cfg(test)]
mod tests;
