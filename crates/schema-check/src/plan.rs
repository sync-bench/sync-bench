use sync_bench_kit::{Finding, Report, Severity};

use crate::compare::{
    AppSide, Change, DEPLOY, Index, diff, finding, permission_keyword, plural, verb, who,
};
use crate::{Field, Grant, Schema};

/// What deploying Development to Production would change, before anyone clicks Deploy in the
/// CloudKit Console. Each addition is a note, and the ones Production can never take back say
/// "Permanent". A change Production can't take is an error. A retyped or re-encrypted field is
/// worded as the schema check words it, since it fails saves too; a dropped field fails only here.
/// What only Production has is left out: a deploy leaves it as it is.
pub fn plan_deploy(development: &Schema, production: &Schema) -> Report {
    let mut findings: Vec<Finding> = diff(development, production)
        .iter()
        .filter_map(plan_finding)
        .collect();

    findings.sort_by_key(|finding| finding.severity != Severity::Error);

    Report {
        summary: summary(&findings),
        findings,
    }
}

fn plan_finding(change: &Change<'_>) -> Option<Finding> {
    match *change {
        Change::TypeAdded { name } => Some(type_added(name)),
        Change::FieldAdded {
            type_name,
            name,
            field,
        } => Some(field_added(type_name, name, field)),
        Change::IndexAdded {
            type_name,
            name,
            index,
        } => Some(index_added(type_name, name, index)),
        Change::GrantAdded { type_name, grant } => Some(grant_added(type_name, grant)),
        Change::FieldRemoved { type_name, name } => Some(field_removed(type_name, name)),
        Change::FieldRetyped { .. } | Change::FieldEncryptionChanged { .. } => {
            Some(finding(AppSide::Development, change))
        }
        Change::TypeOnlyInProduction { .. }
        | Change::IndexOnlyInProduction { .. }
        | Change::GrantOnlyInProduction { .. } => None,
    }
}

/// Codes of the additions Production never deletes, counted in the summary.
const PERMANENT: [&str; 2] = ["plan.type-added", "plan.field-added"];

fn type_added(name: &str) -> Finding {
    Finding {
        code: "plan.type-added",
        severity: Severity::Note,
        what: format!("Deploying adds record type `{name}` to Production."),
        breaks: format!(
            "Permanent: Production never deletes a record type, so `{name}` and its fields stay for good."
        ),
        fix: format!(
            "Deploy it if the next build saves `{name}`; if it was only tried out, delete it from Development first."
        ),
        apple_term: Some(DEPLOY),
        location: None,
    }
}

fn field_added(type_name: &str, name: &str, field: &Field) -> Finding {
    let encrypted = if field.encrypted { "encrypted " } else { "" };

    Finding {
        code: "plan.field-added",
        severity: Severity::Note,
        what: format!(
            "Deploying adds field `{name}` to `{type_name}` in Production, as {encrypted}{}.",
            field.field_type
        ),
        breaks: "Permanent: Production never deletes a field or changes its type or encryption."
            .into(),
        fix: format!(
            "Check `{name}`'s type and encryption before deploying; if it was only tried out, delete it from Development first."
        ),
        apple_term: Some(DEPLOY),
        location: None,
    }
}

fn index_added(type_name: &str, name: &str, index: Index) -> Finding {
    let keyword = index.keyword();
    let query = index.query(type_name, name);

    Finding {
        code: "plan.index-added",
        severity: Severity::Note,
        what: format!("Deploying marks field `{name}` on `{type_name}` {keyword} in Production."),
        breaks: format!(
            "Production can then answer a query that {query}, and a later deploy without the index leaves it in place."
        ),
        fix: "Deploy it if the app runs that query; if not, drop the index from Development first."
            .into(),
        apple_term: Some(DEPLOY),
        location: None,
    }
}

fn grant_added(type_name: &str, grant: &Grant) -> Finding {
    let keyword = permission_keyword(grant.permission);
    let role = &grant.role;

    Finding {
        code: "plan.grant-added",
        severity: Severity::Note,
        what: format!("Deploying grants {keyword} on `{type_name}` to `{role}` in Production."),
        breaks: format!(
            "In the public database, {} can then {} `{type_name}` records. In a private database the grant does nothing.",
            who(role),
            verb(grant.permission)
        ),
        fix: format!(
            "Deploy it if `{role}` should have that access; if not, take the grant out of Development first."
        ),
        apple_term: Some("Security Roles"),
        location: None,
    }
}

fn field_removed(type_name: &str, name: &str) -> Finding {
    Finding {
        code: "plan.field-removed",
        severity: Severity::Error,
        what: format!("Production has field `{name}` on `{type_name}`, which Development drops."),
        breaks: "Production never deletes a deployed field, so the deploy fails, and nothing new in Development reaches users.".into(),
        fix: format!(
            "Put `{name}` back in Development; an app that no longer uses a field just stops setting it."
        ),
        apple_term: Some(DEPLOY),
        location: None,
    }
}

fn summary(findings: &[Finding]) -> String {
    let errors = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .count();
    let changes = findings.len() - errors;
    let permanent = findings
        .iter()
        .filter(|finding| PERMANENT.contains(&finding.code))
        .count();

    let changes = match (changes, permanent) {
        (0, _) => "Deploying Development changes nothing in Production.".to_owned(),
        (1, 0) => {
            "Deploying Development makes 1 change in Production, and it isn't permanent.".to_owned()
        }
        (1, 1) => {
            "Deploying Development makes 1 change in Production, and it's permanent.".to_owned()
        }
        (_, 0) => format!(
            "Deploying Development makes {changes} changes in Production, none of them permanent."
        ),
        (_, _) if permanent == changes => format!(
            "Deploying Development makes {changes} changes in Production, all of them permanent."
        ),
        (_, _) => format!(
            "Deploying Development makes {} in Production, {permanent} of them permanent.",
            plural(changes, "change")
        ),
    };

    match errors {
        0 => changes,
        _ => format!(
            "{} must be fixed in Development before deploying. {changes}",
            plural(errors, "error")
        ),
    }
}
