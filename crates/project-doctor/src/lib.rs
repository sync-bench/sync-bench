//! Reads an Xcode project, or the XcodeGen or Tuist spec it's generated from, and checks what
//! iCloud sync needs from its setup: the iCloud entitlement with CloudKit and a container, push,
//! the remote-notification background mode on iOS, container IDs in code that the entitlements
//! list, and the iCloud environment a Release build is signed for. Only targets whose Release
//! entitlements turn on iCloud are checked, so a widget or a debug build without it is left alone.

mod project;
mod source;
mod swift;
mod tuist;
mod xcodegen;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use plist::Value;
use sync_bench_kit::rules::{self, Rule};
use sync_bench_kit::{Error, ErrorCode, Finding, Location, Report, Severity, files, ids};

use project::{IOS_SDK, Target};
use source::{display, is_container_id};

const SERVICES_KEY: &str = "com.apple.developer.icloud-services";
const CONTAINERS_KEY: &str = "com.apple.developer.icloud-container-identifiers";
const ENVIRONMENT_KEY: &str = "com.apple.developer.icloud-container-environment";
/// iOS names push `aps-environment`, and macOS the longer key.
const PUSH_KEYS: &[&str] = &["aps-environment", "com.apple.developer.aps-environment"];
const REMOTE_NOTIFICATION: &str = "remote-notification";

const CAPABILITIES_TERM: &str = "Configuring iCloud services";
const CONTAINERS_TERM: &str = "iCloud Container Identifiers Entitlement";

/// A target's Release entitlements, when they turn on iCloud.
#[derive(Debug)]
struct Entitlements {
    file: PathBuf,
    services: Vec<String>,
    containers: Vec<String>,
    has_push: bool,
    environment: Option<String>,
}

/// Checks every Xcode project, XcodeGen spec and Tuist manifest under `path`, or the one it names.
pub fn doctor(path: &Path) -> Result<Report, Error> {
    let sources = source::find(path)?;

    if sources.projects.is_empty() {
        return Err(Error::new(
            ErrorCode::DoctorNoProject,
            path.display().to_string(),
        ));
    }

    let mut icloud_targets = Vec::new();
    // Every target whose Release configuration names entitlements, iCloud or not, so a missing
    // iCloud can name the files it would go in.
    let mut entitled_files = Vec::new();
    let mut checked = 0;
    for project in &sources.projects {
        for target in project::targets(project)? {
            checked += 1;
            if let Some(file) = target.path_setting("CODE_SIGN_ENTITLEMENTS") {
                entitled_files.push((target.name.clone(), file));
            }
            if let Some(entitlements) = icloud_entitlements(&target)? {
                icloud_targets.push((target, entitlements));
            }
        }
    }

    if icloud_targets.is_empty() {
        let findings = vec![icloud_missing(path, &entitled_files)];
        return Ok(Report {
            summary: summary(checked, &findings),
            findings,
        });
    }

    let mut findings = Vec::new();
    for (target, entitlements) in &icloud_targets {
        findings.extend(target_findings(path, target, entitlements)?);
    }

    let entitled: BTreeSet<&str> = icloud_targets
        .iter()
        .flat_map(|(_, entitlements)| entitlements.containers.iter().map(String::as_str))
        .filter(|id| ids::is_container_id(id))
        .collect();

    for file in &sources.swift {
        for named in source::named_containers(file)? {
            if !entitled.contains(named.id.as_str()) {
                let location = Location {
                    line: Some(named.line),
                    ..at(path, &named.file)
                };
                findings.push(code_container_unlisted(location, &named.id, &entitled));
            }
        }
    }

    Ok(Report {
        summary: summary(icloud_targets.len(), &findings),
        findings,
    })
}

/// The containers and Apple Developer teams of every target whose Release entitlements turn on
/// iCloud.
#[derive(Debug, Default)]
pub struct IcloudIds {
    pub containers: BTreeSet<String>,
    pub teams: BTreeSet<String>,
}

/// Reads the iCloud containers and teams of every project under `path`, as [`doctor`] finds them.
pub fn icloud_ids(path: &Path) -> Result<IcloudIds, Error> {
    let sources = source::find(path)?;
    let mut ids = IcloudIds::default();

    for project in &sources.projects {
        for target in project::targets(project)? {
            if let Some(entitlements) = icloud_entitlements(&target)? {
                ids.containers.extend(entitlements.containers);
                ids.teams.extend(target.setting("DEVELOPMENT_TEAM"));
            }
        }
    }

    Ok(ids)
}

fn icloud_entitlements(target: &Target) -> Result<Option<Entitlements>, Error> {
    let named_file = target.path_setting("CODE_SIGN_ENTITLEMENTS");
    let (file, entitlements) = match (&target.entitlements, named_file) {
        (Some(written), file) => (
            file.unwrap_or_else(|| target.defined_in.clone()),
            written.clone(),
        ),
        (None, Some(file)) => {
            let entitlements = read_plist(&file)?;
            (file, entitlements)
        }
        (None, None) => return Ok(None),
    };

    let uses_icloud =
        entitlements.contains_key(SERVICES_KEY) || entitlements.contains_key(CONTAINERS_KEY);

    if !uses_icloud {
        return Ok(None);
    }

    let has_push = PUSH_KEYS.iter().any(|key| entitlements.contains_key(key));

    Ok(Some(Entitlements {
        services: strings(entitlements.get(SERVICES_KEY)),
        containers: strings(entitlements.get(CONTAINERS_KEY)),
        has_push,
        environment: entitlements
            .get(ENVIRONMENT_KEY)
            .and_then(Value::as_string)
            .map(str::to_owned),
        file,
    }))
}

fn target_findings(
    root: &Path,
    target: &Target,
    entitlements: &Entitlements,
) -> Result<Vec<Finding>, Error> {
    let file = display(root, &entitlements.file);
    let in_entitlements = || at(root, &entitlements.file);
    let mut findings = Vec::new();

    let has_cloudkit = entitlements
        .services
        .iter()
        .any(|service| service == "CloudKit");
    if !has_cloudkit {
        findings.push(cloudkit_missing(&target.name, in_entitlements()));
    }

    if entitlements.containers.is_empty() {
        findings.push(container_missing(&target.name, in_entitlements()));
    }

    for id in &entitlements.containers {
        if !ids::is_container_id(id) {
            findings.push(container_malformed(&target.name, id, in_entitlements()));
        }
    }

    if !entitlements.has_push {
        findings.push(push_missing(&target.name, in_entitlements()));
    }

    // Info.plist keys written in a spec or as build settings live in the file defining the target.
    let (info, info_file) = match (&target.info, target.path_setting("INFOPLIST_FILE")) {
        (Some(written), _) => (Some(written.clone()), target.defined_in.clone()),
        (None, Some(info_file)) => (Some(read_plist(&info_file)?), info_file),
        (None, None) => (None, target.defined_in.clone()),
    };
    let in_info = || at(root, &info_file);

    let mut background_modes = target.list_setting("INFOPLIST_KEY_UIBackgroundModes");
    if let Some(info) = &info {
        background_modes.extend(strings(info.get("UIBackgroundModes")));
    }

    let builds_for_ios = target.setting("SDKROOT").as_deref() == Some(IOS_SDK)
        || target
            .list_setting("SUPPORTED_PLATFORMS")
            .iter()
            .any(|platform| platform == IOS_SDK);
    let wakes_for_pushes = background_modes
        .iter()
        .any(|mode| mode == REMOTE_NOTIFICATION);
    if builds_for_ios && !wakes_for_pushes {
        findings.push(background_mode_missing(&target.name, in_info()));
    }

    if let Some(info) = &info {
        let mut named = Vec::new();
        collect_strings(&Value::Dictionary(info.clone()), &mut named);

        for value in named {
            let id = target.expand(&value);
            let is_unlisted = is_container_id(&id) && !entitlements.containers.contains(&id);

            if is_unlisted {
                findings.push(info_container_unlisted(&target.name, &id, &file, in_info()));
            }
        }
    }

    let environment = app_build::check(&app_build::Build {
        environment: entitlements.environment.clone(),
    });
    for mut finding in environment.findings {
        finding.what = format!("{}: {}", target.name, finding.what);
        finding.location = Some(in_entitlements());
        findings.push(finding);
    }

    Ok(findings)
}

fn read_plist(file: &Path) -> Result<plist::Dictionary, Error> {
    let unreadable = |cause: Box<dyn std::error::Error + Send + Sync>| {
        Error::new(ErrorCode::DoctorFileUnreadable, file.display().to_string()).with_cause(cause)
    };

    files::read_plist(file)
        .map_err(|cause| unreadable(cause.into()))?
        .into_dictionary()
        .ok_or_else(|| unreadable("it isn't a dictionary".into()))
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_string)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn collect_strings(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(string) => found.push(string.clone()),
        Value::Array(items) => items.iter().for_each(|item| collect_strings(item, found)),
        Value::Dictionary(entries) => entries
            .values()
            .for_each(|entry| collect_strings(entry, found)),
        _ => {}
    }
}

fn summary(targets: usize, findings: &[Finding]) -> String {
    let problems = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .count();

    if problems == 0 {
        return format!(
            "Checked the iCloud setup of {}, and found nothing missing.",
            plural(targets, "target")
        );
    }

    format!(
        "Found {} in the iCloud setup of {}.",
        plural(problems, "problem"),
        plural(targets, "target")
    )
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// The file a finding is about, with no line: these files are read as keys and values, not lines.
fn at(root: &Path, file: &Path) -> Location {
    Location {
        shown: display(root, file),
        path: file.to_owned(),
        line: None,
    }
}

fn error(
    rule: &'static Rule,
    what: String,
    breaks: &str,
    fix: String,
    term: &'static str,
    location: Option<Location>,
) -> Finding {
    Finding {
        code: rule.code,
        severity: Severity::Error,
        what,
        breaks: breaks.into(),
        fix,
        apple_term: Some(term),
        location,
    }
}

/// Names the entitlements files the Release configurations use, since that's where iCloud goes
/// when a generator like XcodeGen or Tuist writes the project and Xcode's checkbox won't stick.
/// A lone file is the finding's location; several have no one place to point.
fn icloud_missing(root: &Path, entitled_files: &[(String, PathBuf)]) -> Finding {
    let (what, location) = match entitled_files {
        [] => (
            "No target's Release configuration names an entitlements file, so none turns on iCloud."
                .to_owned(),
            None,
        ),
        [(target, file)] => (
            format!("{target}'s Release entitlements have no iCloud keys, so no target turns on iCloud."),
            Some(at(root, file)),
        ),
        files => {
            let named: Vec<String> = files
                .iter()
                .take(3)
                .map(|(target, file)| format!("`{}` ({target})", display(root, file)))
                .collect();
            let more = files.len().saturating_sub(3);
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            let what = format!(
                "No target's Release entitlements turn on iCloud: {}{more} have no iCloud keys.",
                named.join(", "),
            );
            (what, None)
        }
    };

    error(
        &rules::ICLOUD_MISSING,
        what,
        "The app has no iCloud container, so nothing it saves leaves the device.",
        "Add the iCloud capability to the app target in Signing & Capabilities, tick CloudKit and pick a container. If XcodeGen or Tuist generates the project, add `com.apple.developer.icloud-services` and `com.apple.developer.icloud-container-identifiers` to the app's entitlements file instead.".into(),
        CAPABILITIES_TERM,
        location,
    )
}

fn cloudkit_missing(target: &str, entitlements: Location) -> Finding {
    error(
        &rules::CLOUDKIT_MISSING,
        format!("{target}: the entitlements turn on iCloud without CloudKit."),
        "Every CloudKit call fails for a missing entitlement, so nothing syncs.",
        "Tick CloudKit under iCloud in the target's Signing & Capabilities.".into(),
        "iCloud Services Entitlement",
        Some(entitlements),
    )
}

fn container_missing(target: &str, entitlements: Location) -> Finding {
    error(
        &rules::CONTAINER_MISSING,
        format!("{target}: the entitlements name no iCloud container."),
        "The app has no container to sync with, so every CloudKit call fails.",
        "Pick or add a container under iCloud in the target's Signing & Capabilities.".into(),
        CONTAINERS_TERM,
        Some(entitlements),
    )
}

/// The ID is shown escaped, so a newline in it reads as `\n` rather than breaking the report's line.
fn container_malformed(target: &str, id: &str, entitlements: Location) -> Finding {
    let shown = id.escape_debug();

    error(
        &rules::CONTAINER_MALFORMED,
        format!("{target}: the entitlements name the container `{shown}`, which isn't a container ID."),
        "CloudKit can't open a container by that name, and `sync-bench init` leaves it out of the workflow it writes.",
        "Pick the container again under iCloud in the target's Signing & Capabilities, so its ID is `iCloud.` followed by letters, digits, dots, hyphens and underscores.".into(),
        CONTAINERS_TERM,
        Some(entitlements),
    )
}

fn push_missing(target: &str, entitlements: Location) -> Finding {
    error(
        &rules::PUSH_MISSING,
        format!("{target}: the entitlements have no `aps-environment` key."),
        "CloudKit can't tell the app about a change, so another device's edits arrive only when the app next fetches on its own.",
        "Add the Push Notifications capability to the target.".into(),
        "APS Environment Entitlement",
        Some(entitlements),
    )
}

fn background_mode_missing(target: &str, info: Location) -> Finding {
    error(
        &rules::BACKGROUND_MODE_MISSING,
        format!("{target}: the app's background modes don't include `{REMOTE_NOTIFICATION}`."),
        "A change from another device can't wake the app, so it shows up only after the app is next opened.",
        "Tick Remote notifications under Background Modes in the target's Signing & Capabilities."
            .into(),
        "UIBackgroundModes",
        Some(info),
    )
}

fn info_container_unlisted(target: &str, id: &str, entitlements: &str, info: Location) -> Finding {
    error(
        &rules::CONTAINER_UNLISTED,
        format!(
            "{target}: the Info.plist names the container `{id}`, which `{entitlements}` doesn't list."
        ),
        "Opening a container the app isn't entitled to fails, so nothing syncs.",
        format!(
            "Add `{id}` to the target's iCloud containers, or name one `{entitlements}` lists."
        ),
        CONTAINERS_TERM,
        Some(info),
    )
}

fn code_container_unlisted(location: Location, id: &str, entitled: &BTreeSet<&str>) -> Finding {
    let listed = entitled
        .iter()
        .map(|id| format!("`{id}`"))
        .collect::<Vec<_>>()
        .join(", ");

    error(
        &rules::CONTAINER_UNLISTED,
        format!("the code names the container `{id}`, which no target's entitlements list."),
        "Opening a container the app isn't entitled to fails, so nothing syncs.",
        format!("Add `{id}` to the app target's iCloud containers, or use one it lists: {listed}."),
        CONTAINERS_TERM,
        Some(location),
    )
}
