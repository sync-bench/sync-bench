//! Reads an app's SwiftData models and Core Data model files, and finds what CloudKit sync refuses.
//! The rules are Apple's, from "Creating a Core Data Model for CloudKit". SwiftData syncs through
//! the same Core Data machinery, so its models are held to the same list, and with sync turned on
//! a model that breaks any of them stops the app's store from loading.

mod core_data;
mod find;
mod swift;

use std::path::Path;

use find::ModelFile;
use sync_bench_kit::rules::{self, Rule};
use sync_bench_kit::{Error, Finding, Location, Report, Severity};

const SWIFTDATA_TERM: &str = "Syncing model data across a person's devices";
const CORE_DATA_TERM: &str = "Creating a Core Data Model for CloudKit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    SwiftData,
    CoreData,
}

/// One SwiftData `@Model` class or Core Data entity.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Model {
    name: String,
    source: Source,
    file: ModelFile,
    /// Where a uniqueness constraint covering the whole model is declared, if one is.
    unique_constraint_line: Option<usize>,
    properties: Vec<Property>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Property {
    name: String,
    line: usize,
    kind: PropertyKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PropertyKind {
    Attribute {
        optional: bool,
        has_default: bool,
        unique: bool,
    },
    Relationship {
        target: String,
        optional: bool,
        has_inverse: bool,
        deny_delete: bool,
    },
}

/// Lints every SwiftData model and Core Data model file under `path`, or the one file it names.
pub fn lint(path: &Path) -> Result<Report, Error> {
    let files = find::model_files(path)?;

    let swift = swift::read(path, &files.swift)?;
    let mut core_data_models = Vec::new();
    for contents in &files.core_data {
        core_data_models.extend(core_data::read(path, contents)?);
    }

    // A model file linted on its own has no app code beside it to say how it syncs.
    let syncs_core_data = files.swift.is_empty() || swift.creates_cloudkit_container;

    let mut synced = Vec::new();
    let mut skipped = Vec::new();
    if swift.syncs_swiftdata {
        synced.extend(swift.models);
    } else if !swift.models.is_empty() {
        skipped.push(format!(
            "Skipped {}, because the app turns SwiftData's CloudKit sync off with `cloudKitDatabase: .none`.",
            plural(swift.models.len(), "SwiftData model")
        ));
    }

    if syncs_core_data {
        synced.extend(core_data_models);
    } else if !core_data_models.is_empty() {
        skipped.push(format!(
            "Skipped {}, because the app never creates an NSPersistentCloudKitContainer.",
            plural(core_data_models.len(), "Core Data model")
        ));
    }

    Ok(report(path, &synced, &skipped))
}

fn report(path: &Path, models: &[Model], skipped: &[String]) -> Report {
    let mut located: Vec<(&str, usize, Finding)> = models.iter().flat_map(findings).collect();
    located.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));

    let findings: Vec<Finding> = located.into_iter().map(|(_, _, finding)| finding).collect();

    let mut summary = summary(path, models.len(), skipped.is_empty(), findings.len());
    for sentence in skipped {
        summary.push(' ');
        summary.push_str(sentence);
    }

    Report { summary, findings }
}

fn summary(path: &Path, models: usize, none_skipped: bool, findings: usize) -> String {
    if models == 0 && none_skipped {
        return format!(
            "Found no SwiftData models or Core Data model files in {}.",
            path.display()
        );
    }

    if models == 0 {
        return "Found no models that sync through CloudKit.".into();
    }

    if findings == 0 {
        return format!(
            "Checked {} for what CloudKit sync refuses, and found nothing.",
            plural(models, "model")
        );
    }

    format!(
        "Found {} in {} that CloudKit sync refuses. With sync turned on, the app's store fails to load until each is fixed.",
        plural(findings, "problem"),
        plural(models, "model")
    )
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

fn findings(model: &Model) -> Vec<(&str, usize, Finding)> {
    let mut found = Vec::new();

    if let Some(line) = model.unique_constraint_line {
        let what = format!("`{}` declares a uniqueness constraint.", model.name);
        found.push((line, unique(model, line, what)));
    }

    for property in &model.properties {
        let property_findings = property_finding(model, property).into_iter();
        found.extend(property_findings.map(|finding| (property.line, finding)));
    }

    found
        .into_iter()
        .map(|(line, finding)| (model.file.shown.as_str(), line, finding))
        .collect()
}

fn property_finding(model: &Model, property: &Property) -> Vec<Finding> {
    let name = format!("`{}.{}`", model.name, property.name);
    let mut found = Vec::new();

    match &property.kind {
        PropertyKind::Attribute {
            optional,
            has_default,
            unique: is_unique,
        } => {
            if *is_unique {
                let what = format!("{name} is marked unique.");
                found.push(unique(model, property.line, what));
            }

            let is_required_without_default = !optional && !has_default;
            if is_required_without_default {
                found.push(required_without_default(model, property.line, &name));
            }
        }
        PropertyKind::Relationship {
            target,
            optional,
            has_inverse,
            deny_delete,
        } => {
            if !optional {
                found.push(relationship_required(model, property.line, &name));
            }

            if !has_inverse {
                found.push(relationship_without_inverse(
                    model,
                    property.line,
                    &name,
                    target,
                ));
            }

            if *deny_delete {
                found.push(relationship_deny_delete(model, property.line, &name));
            }
        }
    }

    found
}

fn finding(
    model: &Model,
    line: usize,
    rule: &'static Rule,
    what: String,
    breaks: &str,
    fix: String,
) -> Finding {
    let apple_term = match model.source {
        Source::SwiftData => SWIFTDATA_TERM,
        Source::CoreData => CORE_DATA_TERM,
    };

    Finding {
        code: rule.code,
        severity: Severity::Error,
        what,
        breaks: breaks.into(),
        fix,
        apple_term: Some(apple_term),
        location: Some(Location {
            shown: model.file.shown.clone(),
            path: model.file.path.clone(),
            line: Some(line),
        }),
    }
}

fn unique(model: &Model, line: usize, what: String) -> Finding {
    let fix = match model.source {
        Source::SwiftData => {
            "Remove `.unique` or `#Unique`, and merge duplicates in code after a sync instead."
        }
        Source::CoreData => {
            "Remove the constraint from the entity in the model editor, and merge duplicates in code after a sync instead."
        }
    };

    finding(
        model,
        line,
        &rules::UNIQUE_CONSTRAINT,
        what,
        "CloudKit can't keep a value unique across devices that save offline, so it refuses the constraint.",
        fix.into(),
    )
}

fn required_without_default(model: &Model, line: usize, name: &str) -> Finding {
    let fix = match model.source {
        Source::SwiftData => "Make it optional, or give it a default value where it's declared.",
        Source::CoreData => "Tick Optional on the attribute, or give it a default value.",
    };

    finding(
        model,
        line,
        &rules::ATTRIBUTE_REQUIRED_WITHOUT_DEFAULT,
        format!("{name} isn't optional and has no default value."),
        "A record from an older version of the app, or one only half synced, can arrive without it.",
        fix.into(),
    )
}

fn relationship_required(model: &Model, line: usize, name: &str) -> Finding {
    let fix = match model.source {
        Source::SwiftData => "Make its type optional with `?`, and handle nil where it's read.",
        Source::CoreData => "Tick Optional on the relationship.",
    };

    finding(
        model,
        line,
        &rules::RELATIONSHIP_REQUIRED,
        format!("{name} is a relationship that isn't optional."),
        "Related records sync one at a time and in any order, so one can arrive before what it points to.",
        fix.into(),
    )
}

fn relationship_without_inverse(model: &Model, line: usize, name: &str, target: &str) -> Finding {
    let fix = match model.source {
        Source::SwiftData => format!(
            "Add a property on `{target}` that points back to `{}`, and name the pair with `@Relationship(inverse:)` on one side.",
            model.name
        ),
        Source::CoreData => format!(
            "Add a relationship on `{target}` back to `{}`, and set it as this one's Inverse in the model editor.",
            model.name
        ),
    };

    finding(
        model,
        line,
        &rules::RELATIONSHIP_WITHOUT_INVERSE,
        format!("{name} points to `{target}` and has no inverse."),
        "CloudKit stores a relationship from both ends, so it needs the inverse to keep them in step.",
        fix,
    )
}

fn relationship_deny_delete(model: &Model, line: usize, name: &str) -> Finding {
    let fix = match model.source {
        Source::SwiftData => "Use `.nullify` or `.cascade` as its delete rule.",
        Source::CoreData => "Set its Delete Rule to Nullify or Cascade in the model editor.",
    };

    finding(
        model,
        line,
        &rules::RELATIONSHIP_DENY_DELETE,
        format!("{name} uses the Deny delete rule."),
        "A delete made on another device has already happened by the time it syncs, so it can't be refused.",
        fix.into(),
    )
}

#[cfg(test)]
mod tests {
    use sync_bench_kit::rules::{Language, RULES};

    use crate::findings;
    use crate::swift::models_in;

    fn codes_found(source: &str) -> Vec<&'static str> {
        models_in(source)
            .iter()
            .flat_map(findings)
            .map(|(_, _, finding)| finding.code)
            .collect()
    }

    #[test]
    fn each_rule_page_shows_swift_that_breaks_its_rule_and_swift_that_passes() {
        let lint_rules = RULES.iter().filter(|rule| rule.code.starts_with("lint."));

        for rule in lint_rules {
            assert_eq!(rule.language, Language::Swift, "{}", rule.code);
            assert_eq!(
                codes_found(rule.before),
                [rule.code],
                "{}'s before",
                rule.code
            );
            assert_eq!(
                codes_found(rule.after),
                [] as [&str; 0],
                "{}'s after",
                rule.code
            );
        }
    }
}
