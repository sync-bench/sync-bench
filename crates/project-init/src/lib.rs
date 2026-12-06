//! Sets an app's repository up for Sync Bench in one command: the schema check's CI step for each
//! CI service the repository already uses, the agent skill, and a section in `AGENTS.md`, after
//! running doctor on the project. A file that exists is kept unless the caller forces it.
//!
//! Bitrise, CircleCI and GitLab keep a whole pipeline in one file the app already has, so init
//! writes only the shared script for them and names the job to add: replacing that file with the
//! recipe would drop the app's own jobs.

mod setup;

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use project_doctor::IcloudIds;
use sync_bench_kit::{Error, ErrorCode, files, ids};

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
        outcomes.push(Outcome {
            path: file.path,
            action: action(&input.path, file, input.force)?,
        });
    }

    // Every path is checked before any is written, so a refusal leaves the repository as it was.
    if !input.dry_run {
        for (file, outcome) in planned.iter().zip(&outcomes) {
            write(&input.path, file, outcome.action)?;
        }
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
    let Some(metadata) = existing(root, file.path)? else {
        return Ok(Action::Write);
    };

    match file.kind {
        Kind::File { .. } if !force => Ok(Action::Keep),
        _ if !metadata.is_file() => Err(file_failed(
            &path,
            "it isn't a regular file, and init replaces or adds to regular files only. Move it aside and run init again",
        )),
        Kind::File { .. } => Ok(Action::Write),
        Kind::Section => {
            let existing = read_resolved(&path)?;
            let has_section = existing.lines().any(|line| line == AGENTS_HEADING);

            Ok(if has_section {
                Action::KeepSection
            } else {
                Action::Append
            })
        }
    }
}

/// What's at `relative` under the root, or `None` when nothing is. A link at the path, or at any
/// folder on the way to it, is refused unless it leads to something inside the repository, like an
/// `AGENTS.md` linked to `CLAUDE.md`: writing through any other could change a file anywhere on this
/// machine.
fn existing(root: &Path, relative: &str) -> Result<Option<fs::Metadata>, Error> {
    let mut path = root.to_owned();
    let mut found = None;

    for component in Path::new(relative).components() {
        path.push(component);

        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(cause) if cause.kind() == ErrorKind::NotFound => return Ok(None),
            Err(cause) => return Err(file_failed(&path, cause)),
        };

        if !metadata.file_type().is_symlink() {
            found = Some(metadata);
            continue;
        }

        match linked_inside(root, &path) {
            Some(target) => found = Some(target),
            None => {
                let error = Error::new(ErrorCode::InitSymlink, path.display().to_string());

                return Err(match fs::read_link(&path) {
                    Ok(target) => error.with_cause(format!("it links to {}", target.display())),
                    Err(_) => error,
                });
            }
        }
    }

    Ok(found)
}

/// What a link leads to, when that's inside the repository. A link to nothing leads nowhere inside.
fn linked_inside(root: &Path, link: &Path) -> Option<fs::Metadata> {
    let root = fs::canonicalize(root).ok()?;
    let target = fs::canonicalize(link).ok()?;

    if target.starts_with(root) {
        fs::metadata(target).ok()
    } else {
        None
    }
}

fn write(root: &Path, file: &Planned, action: Action) -> Result<(), Error> {
    let path = root.join(file.path);

    match action {
        Action::Keep | Action::KeepSection => Ok(()),
        Action::Write => {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|cause| file_failed(folder, cause))?;
            }

            // Only `force` reaches here with a file in place, and `action` has seen it's a regular
            // one. Removing it takes the entry away rather than writing through it.
            if existing(root, file.path)?.is_some() {
                fs::remove_file(&path).map_err(|cause| file_failed(&path, cause))?;
            }

            let mut created = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|cause| file_failed(&path, cause))?;
            created
                .write_all(file.text.as_bytes())
                .map_err(|cause| file_failed(&path, cause))?;

            if file.kind == (Kind::File { executable: true }) {
                created
                    .set_permissions(fs::Permissions::from_mode(0o755))
                    .map_err(|cause| file_failed(&path, cause))?;
            }

            Ok(())
        }
        Action::Append => {
            existing(root, file.path)?;
            let text = read_resolved(&path)?;
            let separator = if text.ends_with('\n') { "\n" } else { "\n\n" };

            OpenOptions::new()
                .append(true)
                .open(resolved(&path)?)
                .and_then(|mut opened| {
                    opened.write_all(format!("{separator}{}", file.text).as_bytes())
                })
                .map_err(|cause| file_failed(&path, cause))
        }
    }
}

/// The file at `path`, through any link `existing` has seen leads inside the repository.
fn resolved(path: &Path) -> Result<PathBuf, Error> {
    fs::canonicalize(path).map_err(|cause| file_failed(path, cause))
}

fn read_resolved(path: &Path) -> Result<String, Error> {
    files::read_text(&resolved(path)?).map_err(|cause| file_failed(path, cause))
}

fn file_failed(path: &Path, cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Error {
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

    if let Some(container) = container(ids) {
        workflow = workflow.replace(EXAMPLE_CONTAINER, container);
    }

    if let Some(team) = team(ids) {
        workflow = workflow.replace(EXAMPLE_TEAM, team);
    }

    workflow
}

/// The project's one container, when it has the shape of one: anything else, a newline included,
/// would be written into the workflow as YAML of the repository's choosing.
fn container(ids: &IcloudIds) -> Option<&str> {
    only(&ids.containers).filter(|id| ids::is_container_id(id))
}

fn team(ids: &IcloudIds) -> Option<&str> {
    only(&ids.teams).filter(|id| ids::is_team_id(id))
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
        if container(ids).is_none() {
            next.push(format!(
                "Replace {EXAMPLE_CONTAINER} in {WORKFLOW_PATH} with the app's iCloud container."
            ));
        }

        if team(ids).is_none() {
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
