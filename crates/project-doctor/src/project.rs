use std::path::{Path, PathBuf};

use plist::{Dictionary, Value};
use sync_bench_kit::{Error, ErrorCode, files};

/// The configuration Xcode's default scheme archives with, so the one a shipped build is signed
/// from.
pub(crate) const RELEASE: &str = "Release";

/// The `SDKROOT` of a target that builds for iPhone or iPad.
pub(crate) const IOS_SDK: &str = "iphoneos";

/// Both name the folder holding the `.xcodeproj`, which a relative path already starts from.
const ROOT_VARIABLES: &[&str] = &[
    "$(SRCROOT)/",
    "${SRCROOT}/",
    "$(PROJECT_DIR)/",
    "${PROJECT_DIR}/",
];

/// Where an app's targets are defined: an Xcode project, or the spec a generator writes one from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Project {
    Xcode(PathBuf),
    /// XcodeGen's `project.yml`.
    XcodeGen(PathBuf),
    /// Tuist's `Project.swift`.
    Tuist(PathBuf),
}

impl Project {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Project::Xcode(path) | Project::XcodeGen(path) | Project::Tuist(path) => path,
        }
    }
}

/// One target of an app's project, as its Release configuration builds it.
#[derive(Debug)]
pub(crate) struct Target {
    pub(crate) name: String,
    /// The project's Release settings with the target's own over them. `.xcconfig` files aren't
    /// read, so entitlements set in one read as none.
    pub(crate) settings: Dictionary,
    /// The folder holding the project or its spec, where a relative path in a setting starts.
    pub(crate) root: PathBuf,
    /// Entitlements a generator writes from its spec, which win over the file the target names.
    pub(crate) entitlements: Option<Dictionary>,
    /// Info.plist keys a generator writes from its spec, which win over the file the target names.
    pub(crate) info: Option<Dictionary>,
    /// The project file or spec the target is defined in.
    pub(crate) defined_in: PathBuf,
}

impl Target {
    /// Sets what a generator derives from its spec, unless the spec sets it as a build setting.
    pub(crate) fn derive_setting(&mut self, key: &str, value: &str) {
        if !self.settings.contains_key(key) {
            self.settings
                .insert(key.to_owned(), Value::String(value.to_owned()));
        }
    }

    pub(crate) fn setting(&self, key: &str) -> Option<String> {
        self.settings
            .get(key)
            .and_then(Value::as_string)
            .map(|value| self.expand(value))
    }

    pub(crate) fn path_setting(&self, key: &str) -> Option<PathBuf> {
        let path = self.settings.get(key).and_then(Value::as_string)?;
        let relative = ROOT_VARIABLES
            .iter()
            .find_map(|root| path.strip_prefix(root))
            .unwrap_or(path);

        Some(self.root.join(self.expand(relative)))
    }

    /// A setting Xcode takes as a list, written either as an array or as one space-separated
    /// string.
    pub(crate) fn list_setting(&self, key: &str) -> Vec<String> {
        match self.settings.get(key) {
            Some(Value::String(words)) => words.split_whitespace().map(str::to_owned).collect(),
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(Value::as_string)
                .map(str::to_owned)
                .collect(),
            _ => vec![],
        }
    }

    /// Replaces each `$(NAME)` or `${NAME}` with the target's setting, one level deep. A name it
    /// has no value for stays as written.
    pub(crate) fn expand(&self, value: &str) -> String {
        let mut expanded = String::new();
        let mut rest = value;

        while let Some(start) = rest.find('$') {
            let (before, reference) = rest.split_at(start);
            expanded.push_str(before);

            let close = match reference.as_bytes().get(1) {
                Some(b'(') => ')',
                Some(b'{') => '}',
                _ => {
                    expanded.push('$');
                    rest = &reference[1..];
                    continue;
                }
            };

            let Some(end) = reference.find(close) else {
                expanded.push_str(reference);
                rest = "";
                break;
            };

            let name = reference[2..end].split(':').next().unwrap_or_default();
            match self.variable(name) {
                Some(value) => expanded.push_str(&value),
                None => expanded.push_str(&reference[..=end]),
            }

            rest = &reference[end + 1..];
        }

        expanded.push_str(rest);
        expanded
    }

    fn variable(&self, name: &str) -> Option<String> {
        self.settings
            .get(name)
            .and_then(Value::as_string)
            .map(str::to_owned)
    }
}

pub(crate) fn targets(project: &Project) -> Result<Vec<Target>, Error> {
    match project {
        Project::Xcode(path) => xcode_targets(path),
        Project::XcodeGen(path) => crate::xcodegen::targets(path),
        Project::Tuist(path) => crate::tuist::targets(path),
    }
}

pub(crate) fn invalid(
    file: &Path,
    cause: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> Error {
    Error::new(ErrorCode::DoctorProjectInvalid, file.display().to_string()).with_cause(cause)
}

/// Every target in the `.xcodeproj` that has a Release configuration, in the project's order.
fn xcode_targets(project: &Path) -> Result<Vec<Target>, Error> {
    let file = project.join("project.pbxproj");

    let document = files::read_plist(&file).map_err(|cause| invalid(&file, cause))?;
    let root = project.parent().unwrap_or(Path::new(".")).to_owned();

    read_targets(&document, &root, &file).ok_or_else(|| {
        invalid(
            &file,
            "its objects aren't laid out as Xcode writes a project",
        )
    })
}

fn read_targets(document: &Value, root: &Path, file: &Path) -> Option<Vec<Target>> {
    let document = document.as_dictionary()?;
    let objects = document.get("objects")?.as_dictionary()?;
    let project = object(objects, document.get("rootObject")?)?;
    let base = release_settings(objects, project).unwrap_or_default();

    let mut targets = Vec::new();

    for id in project.get("targets")?.as_array()? {
        let target = object(objects, id)?;
        let name = target.get("name")?.as_string()?.to_owned();

        let Some(own) = release_settings(objects, target) else {
            continue;
        };

        let mut settings = base.clone();
        for (key, value) in &own {
            settings.insert(key.clone(), value.clone());
        }

        targets.push(Target {
            name,
            settings,
            root: root.to_owned(),
            entitlements: None,
            info: None,
            defined_in: file.to_owned(),
        });
    }

    Some(targets)
}

fn object<'a>(objects: &'a Dictionary, id: &Value) -> Option<&'a Dictionary> {
    objects.get(id.as_string()?)?.as_dictionary()
}

fn release_settings(objects: &Dictionary, owner: &Dictionary) -> Option<Dictionary> {
    let list = object(objects, owner.get("buildConfigurationList")?)?;

    list.get("buildConfigurations")?
        .as_array()?
        .iter()
        .filter_map(|id| object(objects, id))
        .find(|configuration| {
            configuration.get("name").and_then(Value::as_string) == Some(RELEASE)
        })?
        .get("buildSettings")?
        .as_dictionary()
        .cloned()
}
