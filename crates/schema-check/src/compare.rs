use sync_bench_kit::{Finding, Report, Severity};

use crate::{Field, Grant, Permission, RecordType, Schema};

pub(crate) const DEPLOY: &str = "Deploy Schema Changes";

/// Compares a schema file the app ships with against Production. Anything the file declares that
/// Production lacks is an error, because the file says the app saves it.
pub fn compare_schema_file(app: &Schema, production: &Schema) -> Report {
    compare(AppSide::SchemaFile, app, production)
}

/// Compares Development against Production when the app ships no schema file. Something only in
/// Development is a note, since nothing says the app saves it: it may be a type tried and dropped.
pub fn compare_development(development: &Schema, production: &Schema) -> Report {
    compare(AppSide::Development, development, production)
}

#[derive(Clone, Copy)]
pub(crate) enum AppSide {
    SchemaFile,
    Development,
}

impl AppSide {
    fn name(self) -> &'static str {
        match self {
            Self::SchemaFile => "the app's schema file",
            Self::Development => "Development",
        }
    }

    fn unknown_to_production(self) -> Severity {
        match self {
            Self::SchemaFile => Severity::Error,
            Self::Development => Severity::Note,
        }
    }
}

fn compare(side: AppSide, app: &Schema, production: &Schema) -> Report {
    let mut findings: Vec<Finding> = diff(app, production)
        .iter()
        .map(|change| finding(side, change))
        .collect();

    findings.sort_by_key(|finding| finding.severity != Severity::Error);

    Report {
        summary: summary(side, &findings),
        findings,
    }
}

/// One way the app's side differs from Production. The schema check and the deploy plan read the
/// same list, so they can't disagree about what differs.
pub(crate) enum Change<'a> {
    TypeAdded {
        name: &'a str,
    },
    TypeOnlyInProduction {
        name: &'a str,
    },
    FieldAdded {
        type_name: &'a str,
        name: &'a str,
        field: &'a Field,
    },
    FieldRetyped {
        type_name: &'a str,
        name: &'a str,
        app: &'a Field,
        production: &'a Field,
    },
    FieldEncryptionChanged {
        type_name: &'a str,
        name: &'a str,
        app: &'a Field,
    },
    FieldRemoved {
        type_name: &'a str,
        name: &'a str,
    },
    IndexAdded {
        type_name: &'a str,
        name: &'a str,
        index: Index,
    },
    IndexOnlyInProduction {
        type_name: &'a str,
        name: &'a str,
        index: Index,
    },
    GrantAdded {
        type_name: &'a str,
        grant: &'a Grant,
    },
    GrantOnlyInProduction {
        type_name: &'a str,
        grant: &'a Grant,
    },
}

pub(crate) fn diff<'a>(app: &'a Schema, production: &'a Schema) -> Vec<Change<'a>> {
    let mut changes = Vec::new();

    for (name, app_type) in &app.record_types {
        match production.record_types.get(name) {
            Some(production_type) => diff_type(name, app_type, production_type, &mut changes),
            None => changes.push(Change::TypeAdded { name }),
        }
    }

    for name in production.record_types.keys() {
        let only_in_production = !app.record_types.contains_key(name);

        if only_in_production {
            changes.push(Change::TypeOnlyInProduction { name });
        }
    }

    changes
}

fn diff_type<'a>(
    type_name: &'a str,
    app: &'a RecordType,
    production: &'a RecordType,
    changes: &mut Vec<Change<'a>>,
) {
    for (name, app_field) in &app.fields {
        let Some(production_field) = production.fields.get(name) else {
            changes.push(Change::FieldAdded {
                type_name,
                name,
                field: app_field,
            });
            continue;
        };

        let retyped = app_field.field_type != production_field.field_type;
        let encryption_changed = app_field.encrypted != production_field.encrypted;

        if retyped {
            changes.push(Change::FieldRetyped {
                type_name,
                name,
                app: app_field,
                production: production_field,
            });
            continue;
        }

        if encryption_changed {
            changes.push(Change::FieldEncryptionChanged {
                type_name,
                name,
                app: app_field,
            });
        }

        for index in Index::ALL {
            let in_app = index.is_on(app_field);
            let in_production = index.is_on(production_field);

            if in_app && !in_production {
                changes.push(Change::IndexAdded {
                    type_name,
                    name,
                    index,
                });
            } else if in_production && !in_app {
                changes.push(Change::IndexOnlyInProduction {
                    type_name,
                    name,
                    index,
                });
            }
        }
    }

    for name in production.fields.keys() {
        let removed = !app.fields.contains_key(name);

        if removed {
            changes.push(Change::FieldRemoved { type_name, name });
        }
    }

    for grant in app.grants.difference(&production.grants) {
        changes.push(Change::GrantAdded { type_name, grant });
    }

    for grant in production.grants.difference(&app.grants) {
        changes.push(Change::GrantOnlyInProduction { type_name, grant });
    }
}

/// The schema check's finding for a change. The deploy plan reuses it for the changes Production
/// can't take, since those read the same whichever command meets them.
pub(crate) fn finding(side: AppSide, change: &Change<'_>) -> Finding {
    match *change {
        Change::TypeAdded { name } => type_missing_in_production(side, name),
        Change::TypeOnlyInProduction { name } => type_only_in_production(side, name),
        Change::FieldAdded {
            type_name, name, ..
        } => field_missing_in_production(side, type_name, name),
        Change::FieldRetyped {
            type_name,
            name,
            app,
            production,
        } => field_retyped(side, type_name, name, app, production),
        Change::FieldEncryptionChanged {
            type_name,
            name,
            app,
        } => field_encryption_changed(side, type_name, name, app),
        Change::FieldRemoved { type_name, name } => field_removed(side, type_name, name),
        Change::IndexAdded {
            type_name,
            name,
            index,
        } => index_missing_in_production(side, type_name, name, index),
        Change::IndexOnlyInProduction {
            type_name,
            name,
            index,
        } => index_only_in_production(side, type_name, name, index),
        Change::GrantAdded { type_name, grant } => {
            grant_missing_in_production(side, type_name, grant)
        }
        Change::GrantOnlyInProduction { type_name, grant } => {
            grant_only_in_production(side, type_name, grant)
        }
    }
}

fn type_missing_in_production(side: AppSide, name: &str) -> Finding {
    match side {
        AppSide::SchemaFile => Finding {
            code: "schema.type-missing-in-production",
            severity: side.unknown_to_production(),
            what: format!("Production has no record type `{name}`, which the app's schema file declares."),
            breaks: format!("Every save of a `{name}` record fails on a user's device."),
            fix: "Deploy the schema from Development to Production in the CloudKit Console before the build ships.".into(),
            apple_term: Some(DEPLOY),
            location: None,
        },
        AppSide::Development => Finding {
            code: "schema.type-only-in-development",
            severity: side.unknown_to_production(),
            what: format!("Development has record type `{name}`, which Production lacks."),
            breaks: format!("If the app saves a `{name}` record, that save fails on a user's device."),
            fix: "If the app saves it, deploy it and check a schema file in that declares it; if not, nothing needs doing.".into(),
            apple_term: Some(DEPLOY),
            location: None,
        },
    }
}

fn field_missing_in_production(side: AppSide, type_name: &str, name: &str) -> Finding {
    match side {
        AppSide::SchemaFile => Finding {
            code: "schema.field-missing-in-production",
            severity: side.unknown_to_production(),
            what: format!("Production has no field `{name}` on `{type_name}`, which the app's schema file declares."),
            breaks: format!("Every save of a `{type_name}` record that sets `{name}` fails on a user's device."),
            fix: "Deploy the schema from Development to Production in the CloudKit Console before the build ships.".into(),
            apple_term: Some(DEPLOY),
            location: None,
        },
        AppSide::Development => Finding {
            code: "schema.field-only-in-development",
            severity: side.unknown_to_production(),
            what: format!("Development has field `{name}` on `{type_name}`, which Production lacks."),
            breaks: format!("If the app sets `{name}`, every save of that `{type_name}` record fails on a user's device."),
            fix: "If the app sets it, deploy it and check a schema file in that declares it; if not, nothing needs doing.".into(),
            apple_term: Some(DEPLOY),
            location: None,
        },
    }
}

fn field_retyped(
    side: AppSide,
    type_name: &str,
    name: &str,
    app: &Field,
    production: &Field,
) -> Finding {
    Finding {
        code: "schema.field-type-changed",
        severity: Severity::Error,
        what: format!(
            "Field `{name}` on `{type_name}` is {} in {} and {} in Production.",
            app.field_type,
            side.name(),
            production.field_type
        ),
        breaks: format!(
            "Production never changes a deployed field's type, so every save that sets `{name}` as {} fails on a user's device.",
            app.field_type
        ),
        fix: format!(
            "Keep `{name}` as {}, and save the new kind of value under a new field name.",
            production.field_type
        ),
        apple_term: None,
        location: None,
    }
}

fn field_encryption_changed(side: AppSide, type_name: &str, name: &str, app: &Field) -> Finding {
    let (app_state, production_state) = if app.encrypted {
        ("encrypted", "not encrypted")
    } else {
        ("not encrypted", "encrypted")
    };

    Finding {
        code: "schema.field-encryption-changed",
        severity: Severity::Error,
        what: format!(
            "Field `{name}` on `{type_name}` is {app_state} in {} and {production_state} in Production.",
            side.name()
        ),
        breaks: format!(
            "Production never changes a deployed field's encryption, so every save that sets `{name}` fails on a user's device."
        ),
        fix: format!(
            "Keep `{name}` {production_state}, and save the value under a new field name to change it."
        ),
        apple_term: Some("encryptedValues"),
        location: None,
    }
}

/// A note, because the schema check asks whether this build syncs, and it does: Production keeps
/// the field and the build just doesn't set it. The deploy it would break is the deploy plan's
/// error, so a branch that's only behind Production isn't stopped from shipping.
fn field_removed(side: AppSide, type_name: &str, name: &str) -> Finding {
    let side = side.name();

    Finding {
        code: "schema.field-removed",
        severity: Severity::Note,
        what: format!("Production has field `{name}` on `{type_name}`, which {side} doesn't."),
        breaks: format!(
            "Nothing fails in this build: Production keeps `{name}`, and the app just doesn't set it. Deploying {side} would fail, though, because Production never deletes a deployed field."
        ),
        fix: format!(
            "Before the next deploy, put `{name}` back in {side}: merge the branch that added it if this one is only behind, or declare it again and stop setting it if the app no longer uses it."
        ),
        apple_term: Some(DEPLOY),
        location: None,
    }
}

/// An index a field can carry. Production refuses a query that uses an index it lacks, so each
/// one is compared on its own.
#[derive(Clone, Copy)]
pub(crate) enum Index {
    Queryable,
    Sortable,
    Searchable,
}

impl Index {
    const ALL: [Self; 3] = [Self::Queryable, Self::Sortable, Self::Searchable];

    pub(crate) fn keyword(self) -> &'static str {
        match self {
            Self::Queryable => "QUERYABLE",
            Self::Sortable => "SORTABLE",
            Self::Searchable => "SEARCHABLE",
        }
    }

    fn is_on(self, field: &Field) -> bool {
        match self {
            Self::Queryable => field.queryable,
            Self::Sortable => field.sortable,
            Self::Searchable => field.searchable,
        }
    }

    /// The query that needs this index, completing "a query that …".
    pub(crate) fn query(self, type_name: &str, name: &str) -> String {
        match self {
            Self::Queryable => format!("filters `{type_name}` records on `{name}`"),
            Self::Sortable => format!("sorts `{type_name}` records by `{name}`"),
            Self::Searchable => format!("searches the text of `{name}` on `{type_name}` records"),
        }
    }
}

fn index_missing_in_production(
    side: AppSide,
    type_name: &str,
    name: &str,
    index: Index,
) -> Finding {
    let keyword = index.keyword();
    let query = index.query(type_name, name);

    match side {
        AppSide::SchemaFile => Finding {
            code: "schema.index-missing-in-production",
            severity: side.unknown_to_production(),
            what: format!("Production doesn't mark field `{name}` on `{type_name}` {keyword}, which the app's schema file does."),
            breaks: format!("Every query that {query} fails on a user's device."),
            fix: "Deploy the schema from Development to Production in the CloudKit Console before the build ships.".into(),
            apple_term: Some(DEPLOY),
            location: None,
        },
        AppSide::Development => Finding {
            code: "schema.index-only-in-development",
            severity: side.unknown_to_production(),
            what: format!("Development marks field `{name}` on `{type_name}` {keyword}, which Production doesn't."),
            breaks: format!("If the app runs a query that {query}, that query fails on a user's device."),
            fix: "If the app runs that query, deploy the index and check a schema file in that declares it; if not, nothing needs doing.".into(),
            apple_term: Some(DEPLOY),
            location: None,
        },
    }
}

fn index_only_in_production(side: AppSide, type_name: &str, name: &str, index: Index) -> Finding {
    let keyword = index.keyword();

    Finding {
        code: "schema.index-only-in-production",
        severity: Severity::Note,
        what: format!(
            "Production marks field `{name}` on `{type_name}` {keyword}, which {} doesn't.",
            side.name()
        ),
        breaks: "Nothing fails: a query the app no longer runs doesn't need the index.".into(),
        fix: format!(
            "Nothing, if the app no longer runs a query that {}; if it does, mark `{name}` {keyword} in the schema again.",
            index.query(type_name, name)
        ),
        apple_term: None,
        location: None,
    }
}

/// Grants decide who may create, read or change a type's records in the public database. In a
/// private database the owner always has full access and grants decide nothing, and the check
/// can't tell which one an app uses, so every grant finding says what happens in each.
fn grant_missing_in_production(side: AppSide, type_name: &str, grant: &Grant) -> Finding {
    let keyword = permission_keyword(grant.permission);
    let role = &grant.role;
    let refused = format!(
        "In the public database, {} can't {} `{type_name}` records, and every try fails on a user's device. In a private database nothing fails.",
        who(role),
        verb(grant.permission)
    );

    match side {
        AppSide::SchemaFile => Finding {
            code: "schema.grant-missing-in-production",
            severity: side.unknown_to_production(),
            what: format!("Production doesn't grant {keyword} on `{type_name}` to `{role}`, which the app's schema file does."),
            breaks: refused,
            fix: "Deploy the schema from Development to Production in the CloudKit Console before the build ships.".into(),
            apple_term: Some(DEPLOY),
            location: None,
        },
        AppSide::Development => Finding {
            code: "schema.grant-only-in-development",
            severity: side.unknown_to_production(),
            what: format!("Development grants {keyword} on `{type_name}` to `{role}`, which Production doesn't."),
            breaks: refused,
            fix: format!("If the app keeps `{type_name}` in the public database, deploy the grant and check a schema file in that declares it; if not, nothing needs doing."),
            apple_term: Some(DEPLOY),
            location: None,
        },
    }
}

fn grant_only_in_production(side: AppSide, type_name: &str, grant: &Grant) -> Finding {
    let keyword = permission_keyword(grant.permission);
    let role = &grant.role;

    Finding {
        code: "schema.grant-only-in-production",
        severity: Severity::Note,
        what: format!(
            "Production grants {keyword} on `{type_name}` to `{role}`, which {} doesn't.",
            side.name()
        ),
        breaks: format!(
            "Nothing fails, but in the public database {} can still {} `{type_name}` records. In a private database the grant does nothing.",
            who(role),
            verb(grant.permission)
        ),
        fix: format!(
            "Nothing, if the app keeps `{type_name}` in a private database or `{role}` should keep that access; if not, take it away in Production's security roles in the CloudKit Console."
        ),
        apple_term: Some("Security Roles"),
        location: None,
    }
}

pub(crate) fn permission_keyword(permission: Permission) -> &'static str {
    match permission {
        Permission::Create => "CREATE",
        Permission::Read => "READ",
        Permission::Write => "WRITE",
    }
}

pub(crate) fn verb(permission: Permission) -> &'static str {
    match permission {
        Permission::Create => "create",
        Permission::Read => "read",
        Permission::Write => "change",
    }
}

pub(crate) fn who(role: &str) -> String {
    match role {
        "_world" => "everyone".into(),
        "_icloud" => "anyone signed in to iCloud".into(),
        "_creator" => "a record's creator".into(),
        _ => format!("users with the `{role}` role"),
    }
}

fn type_only_in_production(side: AppSide, name: &str) -> Finding {
    Finding {
        code: "schema.type-only-in-production",
        severity: Severity::Note,
        what: format!(
            "Production has record type `{name}`, which {} doesn't.",
            side.name()
        ),
        breaks: format!(
            "Nothing fails: Production keeps `{name}` and its records whether or not the app still uses them."
        ),
        fix: format!(
            "Nothing, if the app has stopped using `{name}`; if it still saves one, declare it in the schema again."
        ),
        apple_term: None,
        location: None,
    }
}

fn summary(side: AppSide, findings: &[Finding]) -> String {
    let errors = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .count();
    let notes = findings.len() - errors;

    let counts = match (errors, notes) {
        (0, 0) => format!("Production matches {}.", side.name()),
        (0, _) => format!(
            "Production can take {}, with {}.",
            side.name(),
            plural(notes, "note")
        ),
        (_, 0) => format!(
            "{} between {} and Production will fail on users' devices.",
            plural(errors, "error"),
            side.name()
        ),
        (_, _) => format!(
            "{} between {} and Production will fail on users' devices, plus {}.",
            plural(errors, "error"),
            side.name(),
            plural(notes, "note")
        ),
    };

    match side {
        AppSide::SchemaFile => counts,
        AppSide::Development => format!(
            "{counts} Checked against Development alone, so what Production lacks is a note: check in a schema file the app ships with to make it an error."
        ),
    }
}

pub(crate) fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}
