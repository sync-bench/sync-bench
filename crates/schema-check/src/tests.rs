use std::collections::BTreeSet;
use std::path::Path;

use expect_test::expect;
use sync_bench_kit::{ErrorCode, ExitCode};

use crate::{
    Field, FieldType, Grant, Permission, Schema, compare_development, compare_schema_file, parse,
    plan_deploy, read,
};

const PIKOS_CHECKED_IN: &str = include_str!("../fixtures/pikos/checked-in.ckdb");
const PIKOS_EXPORTS: [&str; 4] = [
    include_str!("../fixtures/pikos/development.ckdb"),
    include_str!("../fixtures/pikos/production.ckdb"),
    include_str!("../fixtures/pikos/staging-development.ckdb"),
    include_str!("../fixtures/pikos/staging-production.ckdb"),
];
const PIKOS_PRODUCTION: &str = PIKOS_EXPORTS[1];
const SWIFTDATA_MADE_UP: &str = include_str!("../fixtures/swiftdata-made-up.ckdb");

fn type_names(schema: &Schema) -> BTreeSet<&str> {
    schema.record_types.keys().map(String::as_str).collect()
}

#[test]
fn pikos_schema_file_and_every_environment_name_the_same_record_types() {
    let checked_in = parse(PIKOS_CHECKED_IN).unwrap();

    assert_eq!(checked_in.record_types.len(), 14);

    for export in PIKOS_EXPORTS {
        assert_eq!(type_names(&parse(export).unwrap()), type_names(&checked_in));
    }
}

#[test]
fn pikos_schema_file_reads_like_the_export_despite_its_quoting_and_order() {
    let mut checked_in = parse(PIKOS_CHECKED_IN).unwrap();
    let production = parse(PIKOS_PRODUCTION).unwrap();

    let body = checked_in.record_types.get_mut("body").unwrap();
    body.fields.remove("file");

    assert_eq!(checked_in, production);
}

#[test]
fn pikos_saves_an_asset_no_environment_has() {
    let checked_in = parse(PIKOS_CHECKED_IN).unwrap();
    let file = &checked_in.record_types["body"].fields["file"];

    assert_eq!(
        file,
        &Field {
            field_type: FieldType::Asset,
            encrypted: false,
            queryable: false,
            sortable: false,
            searchable: false,
        }
    );

    for export in PIKOS_EXPORTS {
        let environment = parse(export).unwrap();

        assert!(!environment.record_types["body"].fields.contains_key("file"));
    }
}

#[test]
fn reads_each_fields_type_encryption_and_indexes() {
    let production = parse(PIKOS_PRODUCTION).unwrap();
    let page = &production.record_types["page"];

    assert_eq!(
        production.record_types["Users"].fields["roles"].field_type,
        FieldType::List(Box::new(FieldType::Int64))
    );
    assert!(page.fields["___recordID"].queryable);
    assert!(!page.fields["___recordID"].encrypted);
    assert!(page.fields["fmt"].encrypted);
    assert_eq!(page.fields["fmt"].field_type, FieldType::Int64);
    assert_eq!(
        page.grants,
        BTreeSet::from([
            Grant {
                permission: Permission::Create,
                role: "_icloud".to_owned(),
            },
            Grant {
                permission: Permission::Read,
                role: "_world".to_owned(),
            },
            Grant {
                permission: Permission::Write,
                role: "_creator".to_owned(),
            },
        ])
    );
}

#[test]
fn reads_a_swiftdata_schema() {
    let schema = parse(SWIFTDATA_MADE_UP).unwrap();
    let attachment = &schema.record_types["CD_Attachment"];

    assert_eq!(
        type_names(&schema),
        BTreeSet::from(["CD_Attachment", "CD_Note"])
    );
    assert_eq!(
        attachment.fields["CD_data_ckAsset"].field_type,
        FieldType::Asset
    );
    assert_eq!(
        attachment.fields["CD_entityName"].field_type,
        FieldType::String
    );
}

#[test]
fn reads_roles_grouped_grants_indexes_and_lowercase_keywords() {
    let schema = parse(
        "-- a comment\n\
         define schema\n\
         create role Editors;\n\
         record type Item (\n\
             tags LIST<STRING> QUERYABLE SEARCHABLE,\n\
             rank DOUBLE SORTABLE,\n\
             grant read, write to Editors\n\
         );\n",
    )
    .unwrap();
    let item = &schema.record_types["Item"];

    assert_eq!(schema.roles, BTreeSet::from(["Editors".to_owned()]));
    assert!(item.fields["tags"].queryable && item.fields["tags"].searchable);
    assert!(item.fields["rank"].sortable);
    assert_eq!(item.grants.len(), 2);
}

#[test]
fn a_file_that_doesnt_parse_says_where_and_what_was_expected() {
    let messages: Vec<String> = [
        "RECORD TYPE Item ( a STRING );",
        "DEFINE SCHEMA RECORD TYPE Item ( a STRNG );",
        "DEFINE SCHEMA\nRECORD TYPE Item (\n  a STRING,\n  a INT64\n);",
        "DEFINE SCHEMA RECORD TYPE Item ( a STRING );\nRECORD TYPE Item ( b STRING );",
        "DEFINE SCHEMA RECORD TYPE Item ( a STRING, GRANT READ TO );",
        "DEFINE SCHEMA RECORD TYPE \"Item ( a STRING );",
        "DEFINE SCHEMA RECORD TYPE Item ( a STRING )",
    ]
    .iter()
    .map(|text| parse(text).unwrap_err().to_string())
    .collect();

    expect![[r#"
        line 1: expected `DEFINE`, found `RECORD`
        line 1: expected a field type, found `STRNG`
        line 4: field `a` is listed twice in `Item`
        line 2: record type `Item` is defined twice
        line 1: expected a role name, found `)`
        line 1: a quoted name has no closing `"`
        line 1: expected `;`, found the end of the file"#]]
    .assert_eq(&messages.join("\n"));
}

#[test]
fn reading_a_missing_or_malformed_file_names_the_error_and_keeps_its_cause() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");

    let missing = read(&fixtures.join("missing.ckdb")).unwrap_err();
    let directory = read(&fixtures.join("pikos")).unwrap_err();

    assert_eq!(missing.code, ErrorCode::SchemaFileUnreadable);
    assert!(missing.cause.is_some());
    assert_eq!(directory.code, ErrorCode::SchemaFileUnreadable);

    let invalid = read(&fixtures.join("../Cargo.toml")).unwrap_err();

    assert_eq!(invalid.code, ErrorCode::SchemaFileInvalid);
    assert!(
        invalid
            .cause
            .is_some_and(|cause| cause.to_string().starts_with("line 1:"))
    );
}

#[test]
fn reads_a_schema_file_from_disk() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/pikos/production.ckdb");

    assert_eq!(read(&path).unwrap(), parse(PIKOS_PRODUCTION).unwrap());
}

const PRODUCTION_SIDE: &str = "DEFINE SCHEMA\n\
    RECORD TYPE Note (\n\
        title ENCRYPTED STRING,\n\
        pinned INT64,\n\
        color STRING,\n\
        archived INT64\n\
    );\n\
    RECORD TYPE Legacy ( name STRING );\n";

const APP_SIDE: &str = "DEFINE SCHEMA\n\
    RECORD TYPE Note (\n\
        title STRING,\n\
        pinned STRING,\n\
        color STRING,\n\
        body ENCRYPTED STRING\n\
    );\n\
    RECORD TYPE Tag ( name STRING );\n";

#[test]
fn pikos_schema_file_fails_on_the_asset_production_lacks() {
    let report = compare_schema_file(
        &parse(PIKOS_CHECKED_IN).unwrap(),
        &parse(PIKOS_PRODUCTION).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Findings);
    expect![[r#"
        1 error between the app's schema file and Production will fail on users' devices.

        error[schema.field-missing-in-production]: Production has no field `file` on `body`, which the app's schema file declares.
          Every save of a `body` record that sets `file` fails on a user's device.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes
    "#]].assert_eq(&report.to_text());
}

#[test]
fn a_schema_file_only_behind_production_passes_with_a_note() {
    let report = compare_schema_file(
        &parse(PIKOS_PRODUCTION).unwrap(),
        &parse(PIKOS_CHECKED_IN).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Clean);
    assert_eq!(
        report
            .findings
            .iter()
            .map(|finding| finding.code)
            .collect::<Vec<_>>(),
        ["schema.field-removed"]
    );
}

#[test]
fn pikos_development_matches_production() {
    let production = parse(PIKOS_PRODUCTION).unwrap();
    let report = compare_development(&parse(PIKOS_EXPORTS[0]).unwrap(), &production);

    assert_eq!(report.exit_code(), ExitCode::Clean);
    assert!(report.findings.is_empty());
}

#[test]
fn a_schema_file_fails_on_every_change_production_cant_take() {
    let report = compare_schema_file(&parse(APP_SIDE).unwrap(), &parse(PRODUCTION_SIDE).unwrap());

    assert_eq!(report.exit_code(), ExitCode::Findings);
    expect![[r#"
        4 errors between the app's schema file and Production will fail on users' devices, plus 2 notes.

        error[schema.field-missing-in-production]: Production has no field `body` on `Note`, which the app's schema file declares.
          Every save of a `Note` record that sets `body` fails on a user's device.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes

        error[schema.field-type-changed]: Field `pinned` on `Note` is STRING in the app's schema file and INT64 in Production.
          Production never changes a deployed field's type, so every save that sets `pinned` as STRING fails on a user's device.
          Fix: Keep `pinned` as INT64, and save the new kind of value under a new field name.

        error[schema.field-encryption-changed]: Field `title` on `Note` is not encrypted in the app's schema file and encrypted in Production.
          Production never changes a deployed field's encryption, so every save that sets `title` fails on a user's device.
          Fix: Keep `title` encrypted, and save the value under a new field name to change it.
          Apple calls this: encryptedValues

        error[schema.type-missing-in-production]: Production has no record type `Tag`, which the app's schema file declares.
          Every save of a `Tag` record fails on a user's device.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes

        note[schema.field-removed]: Production has field `archived` on `Note`, which the app's schema file doesn't.
          Nothing fails in this build: Production keeps `archived`, and the app just doesn't set it. Deploying the app's schema file would fail, though, because Production never deletes a deployed field.
          Fix: Before the next deploy, put `archived` back in the app's schema file: merge the branch that added it if this one is only behind, or declare it again and stop setting it if the app no longer uses it.
          Apple calls this: Deploy Schema Changes

        note[schema.type-only-in-production]: Production has record type `Legacy`, which the app's schema file doesn't.
          Nothing fails: Production keeps `Legacy` and its records whether or not the app still uses them.
          Fix: Nothing, if the app has stopped using `Legacy`; if it still saves one, declare it in the schema again.
    "#]].assert_eq(&report.to_text());
}

#[test]
fn against_development_what_production_lacks_is_only_a_note() {
    let development = PRODUCTION_SIDE.replace("archived INT64", "archived INT64, body STRING")
        + "RECORD TYPE Tag ( name STRING );";

    let report = compare_development(
        &parse(&development).unwrap(),
        &parse(PRODUCTION_SIDE).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Clean);
    expect![[r#"
        Production can take Development, with 2 notes. Checked against Development alone, so what Production lacks is a note: check in a schema file the app ships with to make it an error.

        note[schema.field-only-in-development]: Development has field `body` on `Note`, which Production lacks.
          If the app sets `body`, every save of that `Note` record fails on a user's device.
          Fix: If the app sets it, deploy it and check a schema file in that declares it; if not, nothing needs doing.
          Apple calls this: Deploy Schema Changes

        note[schema.type-only-in-development]: Development has record type `Tag`, which Production lacks.
          If the app saves a `Tag` record, that save fails on a user's device.
          Fix: If the app saves it, deploy it and check a schema file in that declares it; if not, nothing needs doing.
          Apple calls this: Deploy Schema Changes
    "#]].assert_eq(&report.to_text());
}

const PRODUCTION_INDEXES: &str = "DEFINE SCHEMA\n\
    RECORD TYPE Note (\n\
        title STRING QUERYABLE,\n\
        created TIMESTAMP SORTABLE,\n\
        body STRING SEARCHABLE,\n\
        color STRING\n\
    );\n";

const APP_INDEXES: &str = "DEFINE SCHEMA\n\
    RECORD TYPE Note (\n\
        title STRING QUERYABLE SORTABLE,\n\
        created TIMESTAMP,\n\
        body STRING SEARCHABLE,\n\
        color STRING QUERYABLE SEARCHABLE\n\
    );\n";

#[test]
fn a_schema_file_fails_on_each_index_production_lacks() {
    let report = compare_schema_file(
        &parse(APP_INDEXES).unwrap(),
        &parse(PRODUCTION_INDEXES).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Findings);
    expect![[r#"
        3 errors between the app's schema file and Production will fail on users' devices, plus 1 note.

        error[schema.index-missing-in-production]: Production doesn't mark field `color` on `Note` QUERYABLE, which the app's schema file does.
          Every query that filters `Note` records on `color` fails on a user's device.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes

        error[schema.index-missing-in-production]: Production doesn't mark field `color` on `Note` SEARCHABLE, which the app's schema file does.
          Every query that searches the text of `color` on `Note` records fails on a user's device.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes

        error[schema.index-missing-in-production]: Production doesn't mark field `title` on `Note` SORTABLE, which the app's schema file does.
          Every query that sorts `Note` records by `title` fails on a user's device.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes

        note[schema.index-only-in-production]: Production marks field `created` on `Note` SORTABLE, which the app's schema file doesn't.
          Nothing fails: a query the app no longer runs doesn't need the index.
          Fix: Nothing, if the app no longer runs a query that sorts `Note` records by `created`; if it does, mark `created` SORTABLE in the schema again.
    "#]].assert_eq(&report.to_text());
}

const PRODUCTION_GRANTS: &str = "DEFINE SCHEMA\n\
    RECORD TYPE Post (\n\
        title STRING,\n\
        GRANT WRITE TO \"_creator\",\n\
        GRANT READ TO \"_world\"\n\
    );\n";

const APP_GRANTS: &str = "DEFINE SCHEMA\n\
    CREATE ROLE Moderators;\n\
    RECORD TYPE Post (\n\
        title STRING,\n\
        GRANT WRITE TO \"_creator\",\n\
        GRANT CREATE TO \"_icloud\",\n\
        GRANT WRITE TO Moderators\n\
    );\n";

#[test]
fn a_schema_file_fails_on_each_grant_production_lacks() {
    let report = compare_schema_file(
        &parse(APP_GRANTS).unwrap(),
        &parse(PRODUCTION_GRANTS).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Findings);
    expect![[r#"
        2 errors between the app's schema file and Production will fail on users' devices, plus 1 note.

        error[schema.grant-missing-in-production]: Production doesn't grant CREATE on `Post` to `_icloud`, which the app's schema file does.
          In the public database, anyone signed in to iCloud can't create `Post` records, and every try fails on a user's device. In a private database nothing fails.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes

        error[schema.grant-missing-in-production]: Production doesn't grant WRITE on `Post` to `Moderators`, which the app's schema file does.
          In the public database, users with the `Moderators` role can't change `Post` records, and every try fails on a user's device. In a private database nothing fails.
          Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
          Apple calls this: Deploy Schema Changes

        note[schema.grant-only-in-production]: Production grants READ on `Post` to `_world`, which the app's schema file doesn't.
          Nothing fails, but in the public database everyone can still read `Post` records. In a private database the grant does nothing.
          Fix: Nothing, if the app keeps `Post` in a private database or `_world` should keep that access; if not, take it away in Production's security roles in the CloudKit Console.
          Apple calls this: Security Roles
    "#]].assert_eq(&report.to_text());
}

#[test]
fn against_development_a_grant_production_lacks_is_only_a_note() {
    let report = compare_development(
        &parse(APP_GRANTS).unwrap(),
        &parse(PRODUCTION_GRANTS).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Clean);
    expect![[r#"
        Production can take Development, with 3 notes. Checked against Development alone, so what Production lacks is a note: check in a schema file the app ships with to make it an error.

        note[schema.grant-only-in-development]: Development grants CREATE on `Post` to `_icloud`, which Production doesn't.
          In the public database, anyone signed in to iCloud can't create `Post` records, and every try fails on a user's device. In a private database nothing fails.
          Fix: If the app keeps `Post` in the public database, deploy the grant and check a schema file in that declares it; if not, nothing needs doing.
          Apple calls this: Deploy Schema Changes

        note[schema.grant-only-in-development]: Development grants WRITE on `Post` to `Moderators`, which Production doesn't.
          In the public database, users with the `Moderators` role can't change `Post` records, and every try fails on a user's device. In a private database nothing fails.
          Fix: If the app keeps `Post` in the public database, deploy the grant and check a schema file in that declares it; if not, nothing needs doing.
          Apple calls this: Deploy Schema Changes

        note[schema.grant-only-in-production]: Production grants READ on `Post` to `_world`, which Development doesn't.
          Nothing fails, but in the public database everyone can still read `Post` records. In a private database the grant does nothing.
          Fix: Nothing, if the app keeps `Post` in a private database or `_world` should keep that access; if not, take it away in Production's security roles in the CloudKit Console.
          Apple calls this: Security Roles
    "#]].assert_eq(&report.to_text());
}

#[test]
fn against_development_an_index_production_lacks_is_only_a_note() {
    let report = compare_development(
        &parse(APP_INDEXES).unwrap(),
        &parse(PRODUCTION_INDEXES).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Clean);
    expect![[r#"
        Production can take Development, with 4 notes. Checked against Development alone, so what Production lacks is a note: check in a schema file the app ships with to make it an error.

        note[schema.index-only-in-development]: Development marks field `color` on `Note` QUERYABLE, which Production doesn't.
          If the app runs a query that filters `Note` records on `color`, that query fails on a user's device.
          Fix: If the app runs that query, deploy the index and check a schema file in that declares it; if not, nothing needs doing.
          Apple calls this: Deploy Schema Changes

        note[schema.index-only-in-development]: Development marks field `color` on `Note` SEARCHABLE, which Production doesn't.
          If the app runs a query that searches the text of `color` on `Note` records, that query fails on a user's device.
          Fix: If the app runs that query, deploy the index and check a schema file in that declares it; if not, nothing needs doing.
          Apple calls this: Deploy Schema Changes

        note[schema.index-only-in-production]: Production marks field `created` on `Note` SORTABLE, which Development doesn't.
          Nothing fails: a query the app no longer runs doesn't need the index.
          Fix: Nothing, if the app no longer runs a query that sorts `Note` records by `created`; if it does, mark `created` SORTABLE in the schema again.

        note[schema.index-only-in-development]: Development marks field `title` on `Note` SORTABLE, which Production doesn't.
          If the app runs a query that sorts `Note` records by `title`, that query fails on a user's device.
          Fix: If the app runs that query, deploy the index and check a schema file in that declares it; if not, nothing needs doing.
          Apple calls this: Deploy Schema Changes
    "#]].assert_eq(&report.to_text());
}

const DEVELOPMENT_TO_DEPLOY: &str = "DEFINE SCHEMA\n\
    RECORD TYPE Post (\n\
        title STRING QUERYABLE,\n\
        body ENCRYPTED STRING,\n\
        GRANT WRITE TO \"_creator\",\n\
        GRANT READ TO \"_world\"\n\
    );\n\
    RECORD TYPE Tag ( name STRING );\n";

const PRODUCTION_BEFORE_DEPLOY: &str = "DEFINE SCHEMA\n\
    RECORD TYPE Post (\n\
        title STRING,\n\
        GRANT WRITE TO \"_creator\"\n\
    );\n\
    RECORD TYPE Legacy ( name STRING );\n";

#[test]
fn a_deploy_plan_lists_each_addition_and_marks_the_permanent_ones() {
    let report = plan_deploy(
        &parse(DEVELOPMENT_TO_DEPLOY).unwrap(),
        &parse(PRODUCTION_BEFORE_DEPLOY).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Clean);
    expect![[r#"
        Deploying Development makes 4 changes in Production, 2 of them permanent.

        note[plan.field-added]: Deploying adds field `body` to `Post` in Production, as encrypted STRING.
          Permanent: Production never deletes a field or changes its type or encryption.
          Fix: Check `body`'s type and encryption before deploying; if it was only tried out, delete it from Development first.
          Apple calls this: Deploy Schema Changes

        note[plan.index-added]: Deploying marks field `title` on `Post` QUERYABLE in Production.
          Production can then answer a query that filters `Post` records on `title`, and a later deploy without the index leaves it in place.
          Fix: Deploy it if the app runs that query; if not, drop the index from Development first.
          Apple calls this: Deploy Schema Changes

        note[plan.grant-added]: Deploying grants READ on `Post` to `_world` in Production.
          In the public database, everyone can then read `Post` records. In a private database the grant does nothing.
          Fix: Deploy it if `_world` should have that access; if not, take the grant out of Development first.
          Apple calls this: Security Roles

        note[plan.type-added]: Deploying adds record type `Tag` to Production.
          Permanent: Production never deletes a record type, so `Tag` and its fields stay for good.
          Fix: Deploy it if the next build saves `Tag`; if it was only tried out, delete it from Development first.
          Apple calls this: Deploy Schema Changes
    "#]].assert_eq(&report.to_text());
}

#[test]
fn a_deploy_plan_fails_on_what_production_cant_take() {
    let report = plan_deploy(&parse(APP_SIDE).unwrap(), &parse(PRODUCTION_SIDE).unwrap());

    assert_eq!(report.exit_code(), ExitCode::Findings);
    expect![[r#"
        3 errors must be fixed in Development before deploying. Deploying Development makes 2 changes in Production, all of them permanent.

        error[schema.field-type-changed]: Field `pinned` on `Note` is STRING in Development and INT64 in Production.
          Production never changes a deployed field's type, so every save that sets `pinned` as STRING fails on a user's device.
          Fix: Keep `pinned` as INT64, and save the new kind of value under a new field name.

        error[schema.field-encryption-changed]: Field `title` on `Note` is not encrypted in Development and encrypted in Production.
          Production never changes a deployed field's encryption, so every save that sets `title` fails on a user's device.
          Fix: Keep `title` encrypted, and save the value under a new field name to change it.
          Apple calls this: encryptedValues

        error[plan.field-removed]: Production has field `archived` on `Note`, which Development drops.
          Production never deletes a deployed field, so the deploy fails, and nothing new in Development reaches users.
          Fix: Put `archived` back in Development; an app that no longer uses a field just stops setting it.
          Apple calls this: Deploy Schema Changes

        note[plan.field-added]: Deploying adds field `body` to `Note` in Production, as encrypted STRING.
          Permanent: Production never deletes a field or changes its type or encryption.
          Fix: Check `body`'s type and encryption before deploying; if it was only tried out, delete it from Development first.
          Apple calls this: Deploy Schema Changes

        note[plan.type-added]: Deploying adds record type `Tag` to Production.
          Permanent: Production never deletes a record type, so `Tag` and its fields stay for good.
          Fix: Deploy it if the next build saves `Tag`; if it was only tried out, delete it from Development first.
          Apple calls this: Deploy Schema Changes
    "#]].assert_eq(&report.to_text());
}

#[test]
fn pikos_development_deploys_nothing() {
    let report = plan_deploy(
        &parse(PIKOS_EXPORTS[0]).unwrap(),
        &parse(PIKOS_PRODUCTION).unwrap(),
    );

    assert_eq!(report.exit_code(), ExitCode::Clean);
    assert!(report.findings.is_empty());
}

/// A pull request controls the schema file the check reads, so it may be a link to a device that
/// never ends, or a file of gigabytes.
#[test]
fn a_linked_or_oversized_schema_file_could_not_check() {
    let folder =
        std::env::temp_dir().join(format!("sync-bench-schema-file-{}", std::process::id()));
    let linked = folder.join("Linked.ckdb");
    let huge = folder.join("Huge.ckdb");
    let real = std::fs::canonicalize("fixtures/pikos/checked-in.ckdb")
        .unwrap_or_else(|error| panic!("{error}"));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).ok();
    std::os::unix::fs::symlink(real, &linked).ok();
    let mut padded = PIKOS_CHECKED_IN.to_owned();
    padded.push_str(&" ".repeat(17 * 1024 * 1024));
    std::fs::write(&huge, padded).ok();

    for file in [&linked, &huge] {
        assert_eq!(
            read(file).map(|_| ()).map_err(|error| error.code),
            Err(ErrorCode::SchemaFileUnreadable),
            "{}",
            file.display()
        );
    }
    std::fs::remove_dir_all(&folder).ok();
}
