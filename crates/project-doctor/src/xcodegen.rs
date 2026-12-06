//! Reads XcodeGen's `project.yml` into the targets the `.xcodeproj` it generates would hold. Spec
//! files it includes and target templates aren't followed.

use std::path::Path;

use plist::{Dictionary, Value};
use serde_yaml_ng::Value as Yaml;
use sync_bench_kit::{Error, files};

use crate::project::{IOS_SDK, RELEASE, Target, invalid};

/// Every target in the spec, in its order.
pub(crate) fn targets(spec: &Path) -> Result<Vec<Target>, Error> {
    let text = files::read_text(spec).map_err(|cause| invalid(spec, cause))?;
    let document: Yaml = serde_yaml_ng::from_str(&text).map_err(|cause| invalid(spec, cause))?;
    let root = spec.parent().unwrap_or(Path::new(".")).to_owned();
    let base = release_settings(document.get("settings"));

    let Some(specs) = document.get("targets").and_then(Yaml::as_mapping) else {
        return Ok(vec![]);
    };

    let mut targets = Vec::new();

    for (name, entry) in specs {
        let Some(name) = name.as_str() else {
            continue;
        };

        let mut settings = base.clone();
        for (key, value) in release_settings(entry.get("settings")) {
            settings.insert(key, value);
        }

        let mut target = Target {
            name: name.to_owned(),
            settings,
            root: root.clone(),
            entitlements: properties(entry.get("entitlements")),
            info: properties(entry.get("info")),
            defined_in: spec.to_owned(),
        };

        if let Some(path) = file_path(entry.get("entitlements")) {
            target.derive_setting("CODE_SIGN_ENTITLEMENTS", path);
        }
        if let Some(path) = file_path(entry.get("info")) {
            target.derive_setting("INFOPLIST_FILE", path);
        }
        if builds_for_ios(entry) {
            target.derive_setting("SDKROOT", IOS_SDK);
        }

        targets.push(target);
    }

    Ok(targets)
}

/// `platform` is one platform or, for a multi-platform target, a list of them.
fn builds_for_ios(target: &Yaml) -> bool {
    ["platform", "supportedDestinations"]
        .iter()
        .any(|key| match target.get(key) {
            Some(Yaml::String(platform)) => platform == "iOS",
            Some(Yaml::Sequence(platforms)) => platforms
                .iter()
                .any(|platform| platform.as_str() == Some("iOS")),
            _ => false,
        })
}

/// Settings written as `base` and `configs`, or as one flat list that every configuration takes.
fn release_settings(settings: Option<&Yaml>) -> Dictionary {
    let Some(settings) = settings.and_then(Yaml::as_mapping) else {
        return Dictionary::new();
    };

    let is_split = ["base", "configs", "groups"]
        .iter()
        .any(|key| settings.contains_key(*key));
    if !is_split {
        return dictionary(settings);
    }

    let mut merged = settings
        .get("base")
        .and_then(Yaml::as_mapping)
        .map(dictionary)
        .unwrap_or_default();

    let release = settings
        .get("configs")
        .and_then(Yaml::as_mapping)
        .into_iter()
        .flatten()
        .find(|(name, _)| {
            name.as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(RELEASE))
        })
        .and_then(|(_, values)| values.as_mapping());
    for (key, value) in release.map(dictionary).unwrap_or_default() {
        merged.insert(key, value);
    }

    merged
}

fn file_path(spec: Option<&Yaml>) -> Option<&str> {
    spec?.get("path")?.as_str()
}

/// The keys XcodeGen writes into the file, which replace whatever the file holds.
fn properties(spec: Option<&Yaml>) -> Option<Dictionary> {
    spec?.get("properties")?.as_mapping().map(dictionary)
}

fn dictionary(mapping: &serde_yaml_ng::Mapping) -> Dictionary {
    mapping
        .iter()
        .filter_map(|(key, value)| Some((key.as_str()?.to_owned(), plist_value(value)?)))
        .collect()
}

/// A number reads as the string Xcode would be given, since build settings are strings.
fn plist_value(value: &Yaml) -> Option<Value> {
    match value {
        Yaml::String(text) => Some(Value::String(text.clone())),
        Yaml::Bool(flag) => Some(Value::Boolean(*flag)),
        Yaml::Number(number) => Some(Value::String(number.to_string())),
        Yaml::Sequence(items) => Some(Value::Array(items.iter().filter_map(plist_value).collect())),
        Yaml::Mapping(mapping) => Some(Value::Dictionary(dictionary(mapping))),
        Yaml::Tagged(tagged) => plist_value(&tagged.value),
        Yaml::Null => None,
    }
}
