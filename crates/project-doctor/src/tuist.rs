//! Reads Tuist's `Project.swift` into the targets the `.xcodeproj` it generates would hold, from
//! the literals written in the file. A project built through helper functions can't be read this
//! way, and says so rather than reading as a project without iCloud.

use std::path::Path;

use plist::{Dictionary, Value};
use sync_bench_kit::{Error, files};

use crate::project::{IOS_SDK, RELEASE, Target, invalid};
use crate::swift::{self, Expr};

/// Tuist's destinations and platforms that build for iPhone or iPad.
const IOS_DESTINATIONS: &[&str] = &["iOS", "iPhone", "iPad"];

/// Every target in the manifest's `Project(…)`, in its order.
pub(crate) fn targets(manifest: &Path) -> Result<Vec<Target>, Error> {
    let source = files::read_text(manifest).map_err(|cause| invalid(manifest, cause))?;
    let bindings = swift::bindings(&source).map_err(|cause| invalid(manifest, cause))?;
    let root = manifest.parent().unwrap_or(Path::new(".")).to_owned();

    let Some(project) = bindings
        .iter()
        .map(|(_, value)| value)
        .find(|value| value.is_call(&["Project"]))
    else {
        return Err(invalid(
            manifest,
            "it has no `let project = Project(…)` written out in the file",
        ));
    };

    let Some(Expr::List(entries)) = project.arg("targets") else {
        return Err(invalid(
            manifest,
            "its project's targets aren't a list written out in the file",
        ));
    };

    let base = release_settings(project.arg("settings"));
    let mut targets = Vec::new();

    for (index, entry) in entries.iter().enumerate() {
        let entry = resolve(entry, &bindings);
        let name = match entry.arg("name") {
            Some(Expr::Str(name)) if entry.is_call(&["target", "Target"]) => name,
            _ => {
                return Err(invalid(
                    manifest,
                    format!(
                        "target {} isn't a `.target(name: \"…\", …)` written out in the file",
                        index + 1
                    ),
                ));
            }
        };

        targets.push(target(name, entry, &base, &root, manifest));
    }

    Ok(targets)
}

fn target(name: &str, entry: &Expr, base: &Dictionary, root: &Path, manifest: &Path) -> Target {
    let mut settings = base.clone();
    for (key, value) in release_settings(entry.arg("settings")) {
        settings.insert(key, value);
    }

    let mut target = Target {
        name: name.to_owned(),
        settings,
        root: root.to_owned(),
        entitlements: inline(entry.arg("entitlements")),
        info: inline(entry.arg("infoPlist")),
        defined_in: manifest.to_owned(),
    };

    if let Some(path) = entry.arg("entitlements").and_then(file_path) {
        target.derive_setting("CODE_SIGN_ENTITLEMENTS", path);
    }
    if let Some(path) = entry.arg("infoPlist").and_then(file_path) {
        target.derive_setting("INFOPLIST_FILE", path);
    }

    let builds_for_ios = ["destinations", "platform"]
        .iter()
        .filter_map(|label| entry.arg(label))
        .any(names_ios);
    if builds_for_ios {
        target.derive_setting("SDKROOT", IOS_SDK);
    }

    target
}

/// A target written as a constant elsewhere in the file reads as that constant's value.
fn resolve<'a>(entry: &'a Expr, bindings: &'a [(String, Expr)]) -> &'a Expr {
    let Expr::Name(name) = entry else {
        return entry;
    };

    bindings
        .iter()
        .find(|(bound, _)| bound == name)
        .map_or(entry, |(_, value)| value)
}

fn names_ios(destinations: &Expr) -> bool {
    match destinations {
        Expr::Member(name) => IOS_DESTINATIONS.contains(&name.as_str()),
        Expr::List(items) => items.iter().any(names_ios),
        _ => false,
    }
}

/// `.settings(base: […], configurations: [.release(name: .release, settings: […]), …])`.
fn release_settings(settings: Option<&Expr>) -> Dictionary {
    let Some(settings) = settings.filter(|settings| settings.is_call(&["settings"])) else {
        return Dictionary::new();
    };

    let mut merged = settings
        .arg("base")
        .and_then(plist_value)
        .and_then(Value::into_dictionary)
        .unwrap_or_default();

    let configurations = match settings.arg("configurations") {
        Some(Expr::List(items)) => items.as_slice(),
        _ => &[],
    };
    let release = configurations
        .iter()
        .find(|configuration| is_release(configuration))
        .and_then(|configuration| configuration.arg("settings"))
        .and_then(plist_value)
        .and_then(Value::into_dictionary);
    for (key, value) in release.unwrap_or_default() {
        merged.insert(key, value);
    }

    merged
}

fn is_release(configuration: &Expr) -> bool {
    match configuration.arg("name") {
        Some(Expr::Member(name) | Expr::Str(name)) => name.eq_ignore_ascii_case(RELEASE),
        Some(_) => false,
        None => configuration.is_call(&["release"]),
    }
}

/// A path written as a string, `.file(path:)` or `.relativeToManifest(…)`. Other roots aren't
/// followed, so a file named that way is left unread.
fn file_path(value: &Expr) -> Option<&str> {
    match value {
        Expr::Str(path) => Some(path),
        Expr::Call { name, .. } if name == "file" => value.arg("path").and_then(file_path),
        Expr::Call { name, .. } if name == "relativeToManifest" => {
            value.first_arg().and_then(file_path)
        }
        _ => None,
    }
}

/// Keys written in the manifest: `.dictionary(…)`, or `.extendingDefault(with:)`, whose defaults
/// hold nothing iCloud reads.
fn inline(value: Option<&Expr>) -> Option<Dictionary> {
    let value = value?;
    let keys = match value {
        Expr::Call { name, .. } if name == "dictionary" => value.first_arg(),
        Expr::Call { name, .. } if name == "extendingDefault" => value.arg("with"),
        _ => None,
    };

    keys.and_then(plist_value).and_then(Value::into_dictionary)
}

fn plist_value(value: &Expr) -> Option<Value> {
    match value {
        Expr::Str(text) => Some(Value::String(text.clone())),
        Expr::Bool(flag) => Some(Value::Boolean(*flag)),
        Expr::List(items) => Some(Value::Array(items.iter().filter_map(plist_value).collect())),
        Expr::Dict(entries) => Some(Value::Dictionary(
            entries
                .iter()
                .filter_map(|(key, value)| match key {
                    Expr::Str(key) => Some((key.clone(), plist_value(value)?)),
                    _ => None,
                })
                .collect(),
        )),
        Expr::Call { name, .. }
            if matches!(name.as_str(), "string" | "array" | "dictionary" | "boolean") =>
        {
            value.first_arg().and_then(plist_value)
        }
        _ => None,
    }
}
