use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use expect_test::expect_file;
use sync_bench_kit::ExitCode;

use super::{
    AGENTS_PATH, Action, EXAMPLE_APP_SCHEMA, EXAMPLE_CONTAINER, EXAMPLE_TEAM, Init, SKILL,
    SKILL_PATH, WORKFLOW_PATH, action_workflow, agents_section, init,
};

const FIXTURE: &str = "fixtures/app";

fn dry_run(path: &Path) -> Init {
    Init {
        path: path.to_owned(),
        force: false,
        dry_run: true,
    }
}

/// A copy of the fixture app in a folder of its own, since init writes into it.
fn scratch_app(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sync-bench-init-{name}-{}", std::process::id()));
    let files = [
        "App.xcodeproj/project.pbxproj",
        "App/App.entitlements",
        ".github/workflows/tests.yml",
        "AGENTS.md",
    ];

    fs::remove_dir_all(&root).ok();
    for file in files {
        let to = root.join(file);
        let folder = to.parent().unwrap_or(&root);

        fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
        fs::copy(Path::new(FIXTURE).join(file), &to)
            .unwrap_or_else(|error| panic!("{}: {error}", to.display()));
    }

    root
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn actions(input: &Init) -> Vec<(&'static str, Action)> {
    init(input)
        .unwrap_or_else(|error| panic!("init couldn't run: {}", error.to_text()))
        .outcomes
        .into_iter()
        .map(|outcome| (outcome.path, outcome.action))
        .collect()
}

#[test]
fn a_dry_run_names_each_file_and_the_steps_left() {
    let setup = init(&dry_run(Path::new(FIXTURE)))
        .unwrap_or_else(|error| panic!("init couldn't run: {}", error.to_text()));

    assert_eq!(setup.exit_code(), ExitCode::Clean);
    expect_file!["../fixtures/app.init.txt"].assert_eq(&setup.to_text());
    expect_file!["../fixtures/app.init.json"].assert_eq(&setup.to_json());
}

#[test]
fn a_dry_run_writes_nothing() {
    let root = scratch_app("dry-run");

    init(&dry_run(&root)).unwrap_or_else(|error| panic!("{}", error.to_text()));

    assert!(!root.join(WORKFLOW_PATH).exists());
    assert!(!root.join(SKILL_PATH).exists());
    assert!(!read(root.join(AGENTS_PATH)).contains("## Sync Bench"));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn writes_once_and_keeps_what_exists_unless_forced() {
    let root = scratch_app("write");
    let write = Init {
        dry_run: false,
        ..dry_run(&root)
    };

    assert_eq!(
        actions(&write),
        [
            (WORKFLOW_PATH, Action::Write),
            (SKILL_PATH, Action::Write),
            (AGENTS_PATH, Action::Append),
        ]
    );

    let workflow = read(root.join(WORKFLOW_PATH));
    let agents = read(root.join(AGENTS_PATH));

    assert!(workflow.contains("container: iCloud.dev.example.app"));
    assert!(workflow.contains("team: EXAMPLE123"));
    assert_eq!(read(root.join(SKILL_PATH)), SKILL);
    assert!(agents.starts_with("# App\n"));
    assert!(agents.ends_with(&agents_section(SKILL)));

    assert_eq!(
        actions(&write),
        [
            (WORKFLOW_PATH, Action::Keep),
            (SKILL_PATH, Action::Keep),
            (AGENTS_PATH, Action::KeepSection),
        ]
    );

    let forced = Init {
        force: true,
        ..write
    };

    assert_eq!(
        actions(&forced),
        [
            (WORKFLOW_PATH, Action::Write),
            (SKILL_PATH, Action::Write),
            (AGENTS_PATH, Action::KeepSection),
        ]
    );
    assert_eq!(read(root.join(AGENTS_PATH)), agents);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn other_services_get_the_shared_script_and_their_job_named() {
    let root = scratch_app("services");
    fs::remove_dir_all(root.join(".github")).ok();
    fs::write(root.join("bitrise.yml"), "format_version: \"13\"\n").ok();
    fs::write(root.join(".gitlab-ci.yml"), "stages: []\n").ok();
    fs::create_dir_all(root.join("ci_scripts")).ok();

    let write = Init {
        dry_run: false,
        ..dry_run(&root)
    };
    let setup = init(&write).unwrap_or_else(|error| panic!("{}", error.to_text()));
    let paths: Vec<&str> = setup.outcomes.iter().map(|outcome| outcome.path).collect();
    let script = root.join("scripts/sync-bench-check.sh");
    let mode = fs::metadata(&script).map_or(0, |metadata| metadata.permissions().mode());

    assert_eq!(
        paths,
        [
            "ci_scripts/ci_post_xcodebuild.sh",
            "ci_scripts/check.sh",
            "scripts/sync-bench-check.sh",
            SKILL_PATH,
            AGENTS_PATH,
        ]
    );
    assert_eq!(mode & 0o777, 0o755);
    assert_eq!(read(root.join("bitrise.yml")), "format_version: \"13\"\n");
    assert!(
        setup
            .next
            .iter()
            .any(|step| step.contains("to bitrise.yml"))
    );
    assert!(
        setup
            .next
            .iter()
            .any(|step| step.contains("to .gitlab-ci.yml"))
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_folder_without_a_project_could_not_check() {
    let error = init(&dry_run(Path::new("fixtures/app/.github")))
        .err()
        .unwrap_or_else(|| panic!("init ran without an Xcode project"));

    assert_eq!(error.exit_code(), ExitCode::CouldNotCheck);
}

#[test]
fn the_action_workflow_has_the_values_init_replaces() {
    let workflow = action_workflow();

    assert!(workflow.contains("uses: sync-bench/schema-check@"));
    assert!(workflow.contains(EXAMPLE_CONTAINER));
    assert!(workflow.contains(EXAMPLE_TEAM));
    assert!(workflow.contains(EXAMPLE_APP_SCHEMA));
}

/// The site's `/agents.md` serves this file, so the section a person pastes and the one init
/// writes are the same.
#[test]
fn the_agents_section_is_the_skill_one_level_down() {
    expect_file!["../../../skills/sync-bench/agents-section.md"].assert_eq(&agents_section(SKILL));
}
