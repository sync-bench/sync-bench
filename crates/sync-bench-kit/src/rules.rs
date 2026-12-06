//! Every rule `sync-bench lint` and `sync-bench doctor` check, in plain words: what CloudKit
//! refuses, why, and a before and after. One catalogue serves the link each finding prints,
//! `sync-bench explain <rule>` and the site's page per rule, so the three can't disagree.

use serde_json::{Value, json};

use crate::{SCHEMA_VERSION, SITE};

/// The language a rule's before and after are written in, which the site highlights them as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Swift,
    /// An entitlements file or Info.plist.
    Plist,
}

impl Language {
    fn as_str(self) -> &'static str {
        match self {
            Self::Swift => "swift",
            Self::Plist => "xml",
        }
    }
}

#[derive(Debug)]
pub struct Rule {
    /// The code its findings carry: `lint.unique-constraint`.
    pub code: &'static str,
    /// What the rule catches, as a page title.
    pub title: &'static str,
    /// What CloudKit refuses, in one sentence.
    pub refuses: &'static str,
    pub why: &'static str,
    pub language: Language,
    /// The smallest app code or file that breaks the rule.
    pub before: &'static str,
    /// The same code or file, fixed.
    pub after: &'static str,
    /// A finding for this rule exactly as the CLI prints it, from the golden output of a fixture.
    pub finding: &'static str,
}

impl Rule {
    /// The page's path segment: `lint.unique-constraint` becomes `lint-unique-constraint`.
    pub fn slug(&self) -> String {
        self.code.replace('.', "-")
    }

    pub fn page_url(&self) -> String {
        format!("{SITE}/rules/{}", self.slug())
    }

    pub fn to_value(&self) -> Value {
        json!({
            "code": self.code,
            "slug": self.slug(),
            "title": self.title,
            "refuses": self.refuses,
            "why": self.why,
            "language": self.language.as_str(),
            "before": self.before,
            "after": self.after,
            "finding": self.finding,
            "page": self.page_url(),
        })
    }

    pub fn to_text(&self) -> String {
        format!(
            "{} ({}): {}\n  Why: {}\n\nBefore:\n{}\nAfter:\n{}\nThe finding:\n{}\n\nMore: {}\n",
            self.title,
            self.code,
            self.refuses,
            self.why,
            indented(self.before),
            indented(self.after),
            self.finding,
            self.page_url(),
        )
    }

    pub fn to_json(&self) -> String {
        let document = json!({
            "schemaVersion": SCHEMA_VERSION,
            "rule": self.to_value(),
        });

        format!("{document:#}\n")
    }
}

fn indented(code: &str) -> String {
    code.lines().map(|line| format!("    {line}\n")).collect()
}

/// Finds a rule by its code, `lint.unique-constraint`, its page's slug, `lint-unique-constraint`,
/// or the code without its command, `unique-constraint`, in any case.
pub fn find(query: &str) -> Option<&'static Rule> {
    let wanted = query.trim().to_ascii_lowercase().replace('.', "-");

    RULES.iter().copied().find(|rule| {
        let slug = rule.slug();
        let unprefixed = slug.split_once('-').map_or(slug.as_str(), |(_, rest)| rest);

        slug == wanted || unprefixed == wanted
    })
}

pub const UNIQUE_CONSTRAINT: Rule = Rule {
    code: "lint.unique-constraint",
    title: "A unique attribute or uniqueness constraint",
    refuses: "CloudKit sync refuses a model with a unique attribute or a uniqueness constraint, and the app's store fails to load.",
    why: "Two devices can each save a record with the same value while offline, and by the time they sync both saves have happened, so there is no moment where one could be refused.",
    language: Language::Swift,
    before: r#"@Model
final class Trip {
    @Attribute(.unique) var code: String = ""
    var name: String = ""

    init() {}
}
"#,
    after: r#"@Model
final class Trip {
    var code: String = ""
    var name: String = ""

    init() {}
}
"#,
    finding: "error[lint.unique-constraint]: Models/Trip.swift:6: `Trip.code` is marked unique.
  CloudKit can't keep a value unique across devices that save offline, so it refuses the constraint.
  Fix: Remove `.unique` or `#Unique`, and merge duplicates in code after a sync instead.
  Apple calls this: Syncing model data across a person's devices",
};

pub const ATTRIBUTE_REQUIRED_WITHOUT_DEFAULT: Rule = Rule {
    code: "lint.attribute-required-without-default",
    title: "A required attribute with no default value",
    refuses: "CloudKit sync refuses an attribute that is neither optional nor given a default value, and the app's store fails to load.",
    why: "A record saved by an older version of the app, or one that has only partly synced, can arrive without the attribute, and the store needs a value to put in its place.",
    language: Language::Swift,
    before: r#"@Model
final class Trip {
    var name: String

    init(name: String) {
        self.name = name
    }
}
"#,
    after: r#"@Model
final class Trip {
    var name: String = ""

    init(name: String) {
        self.name = name
    }
}
"#,
    finding: "error[lint.attribute-required-without-default]: Models/Trip.swift:7: `Trip.name` isn't optional and has no default value.
  A record from an older version of the app, or one only half synced, can arrive without it.
  Fix: Make it optional, or give it a default value where it's declared.
  Apple calls this: Syncing model data across a person's devices",
};

pub const RELATIONSHIP_REQUIRED: Rule = Rule {
    code: "lint.relationship-required",
    title: "A relationship that isn't optional",
    refuses: "CloudKit sync refuses a relationship that isn't optional, and the app's store fails to load.",
    why: "Related records sync one at a time and in any order, so a record can arrive before the one it points to, and for that moment the relationship is empty.",
    language: Language::Swift,
    before: r#"@Model
final class Trip {
    @Relationship(deleteRule: .cascade, inverse: \Stop.trip)
    var stops: [Stop] = []

    init() {}
}

@Model
final class Stop {
    var trip: Trip?

    init() {}
}
"#,
    after: r#"@Model
final class Trip {
    @Relationship(deleteRule: .cascade, inverse: \Stop.trip)
    var stops: [Stop]?

    init() {}
}

@Model
final class Stop {
    var trip: Trip?

    init() {}
}
"#,
    finding: "error[lint.relationship-required]: Models/Trip.swift:10: `Trip.stops` is a relationship that isn't optional.
  Related records sync one at a time and in any order, so one can arrive before what it points to.
  Fix: Make its type optional with `?`, and handle nil where it's read.
  Apple calls this: Syncing model data across a person's devices",
};

pub const RELATIONSHIP_DENY_DELETE: Rule = Rule {
    code: "lint.relationship-deny-delete",
    title: "A relationship with the Deny delete rule",
    refuses: "CloudKit sync refuses a relationship whose delete rule is Deny, and the app's store fails to load.",
    why: "A delete made on another device has already happened by the time it arrives, so this device has no way to refuse it.",
    language: Language::Swift,
    before: r#"@Model
final class Trip {
    @Relationship(deleteRule: .deny, inverse: \Stop.trip)
    var stops: [Stop]?

    init() {}
}

@Model
final class Stop {
    var trip: Trip?

    init() {}
}
"#,
    after: r#"@Model
final class Trip {
    @Relationship(deleteRule: .cascade, inverse: \Stop.trip)
    var stops: [Stop]?

    init() {}
}

@Model
final class Stop {
    var trip: Trip?

    init() {}
}
"#,
    finding: "error[lint.relationship-deny-delete]: Models/Trip.swift:10: `Trip.stops` uses the Deny delete rule.
  A delete made on another device has already happened by the time it syncs, so it can't be refused.
  Fix: Use `.nullify` or `.cascade` as its delete rule.
  Apple calls this: Syncing model data across a person's devices",
};

pub const RELATIONSHIP_WITHOUT_INVERSE: Rule = Rule {
    code: "lint.relationship-without-inverse",
    title: "A relationship with no inverse",
    refuses: "CloudKit sync refuses a relationship that has no inverse, and the app's store fails to load.",
    why: "CloudKit stores a relationship from both ends, and keeps the two in step only when the model says which property points back.",
    language: Language::Swift,
    before: r#"@Model
final class Trip {
    var guide: Guide?

    init() {}
}

@Model
final class Guide {
    var name: String = ""

    init() {}
}
"#,
    after: r#"@Model
final class Trip {
    @Relationship(inverse: \Guide.trips)
    var guide: Guide?

    init() {}
}

@Model
final class Guide {
    var name: String = ""
    var trips: [Trip]?

    init() {}
}
"#,
    finding: "error[lint.relationship-without-inverse]: Models/Trip.swift:11: `Trip.guide` points to `Guide` and has no inverse.
  CloudKit stores a relationship from both ends, so it needs the inverse to keep them in step.
  Fix: Add a property on `Guide` that points back to `Trip`, and name the pair with `@Relationship(inverse:)` on one side.
  Apple calls this: Syncing model data across a person's devices",
};

pub const ICLOUD_MISSING: Rule = Rule {
    code: "doctor.icloud-missing",
    title: "No target turns on iCloud",
    refuses: "CloudKit refuses every call from an app with no iCloud entitlement, because it has no container to sync with.",
    why: "The iCloud capability is what gives an app a container, and without it everything the app saves stays on the device it was saved on.",
    language: Language::Plist,
    before: r#"<dict>
    <key>aps-environment</key>
    <string>development</string>
</dict>
"#,
    after: r#"<dict>
    <key>aps-environment</key>
    <string>development</string>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudKit</string>
    </array>
    <key>com.apple.developer.icloud-container-identifiers</key>
    <array>
        <string>iCloud.dev.example.notes</string>
    </array>
</dict>
"#,
    finding: "error[doctor.icloud-missing]: App/App.entitlements: App's Release entitlements have no iCloud keys, so no target turns on iCloud.
  The app has no iCloud container, so nothing it saves leaves the device.
  Fix: Add the iCloud capability to the app target in Signing & Capabilities, tick CloudKit and pick a container. If XcodeGen or Tuist generates the project, add `com.apple.developer.icloud-services` and `com.apple.developer.icloud-container-identifiers` to the app's entitlements file instead.
  Apple calls this: Configuring iCloud services",
};

pub const CLOUDKIT_MISSING: Rule = Rule {
    code: "doctor.cloudkit-missing",
    title: "iCloud turned on without CloudKit",
    refuses: "CloudKit refuses every call from an app whose entitlements turn on iCloud without the CloudKit service.",
    why: "iCloud Documents and key-value storage are separate services, and only `CloudKit` in the iCloud services entitlement lets the app use its container's database.",
    language: Language::Plist,
    before: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudDocuments</string>
    </array>
    <key>com.apple.developer.icloud-container-identifiers</key>
    <array>
        <string>iCloud.dev.example.notes</string>
    </array>
</dict>
"#,
    after: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudDocuments</string>
        <string>CloudKit</string>
    </array>
    <key>com.apple.developer.icloud-container-identifiers</key>
    <array>
        <string>iCloud.dev.example.notes</string>
    </array>
</dict>
"#,
    finding: "error[doctor.cloudkit-missing]: Notes/Notes.entitlements: Notes: the entitlements turn on iCloud without CloudKit.
  Every CloudKit call fails for a missing entitlement, so nothing syncs.
  Fix: Tick CloudKit under iCloud in the target's Signing & Capabilities.
  Apple calls this: iCloud Services Entitlement",
};

pub const CONTAINER_MISSING: Rule = Rule {
    code: "doctor.container-missing",
    title: "iCloud turned on with no container",
    refuses: "CloudKit refuses every call from an app whose entitlements name no iCloud container.",
    why: "A container is where an app's records live, and an app can only open the containers its entitlements list.",
    language: Language::Plist,
    before: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudKit</string>
    </array>
    <key>com.apple.developer.icloud-container-identifiers</key>
    <array/>
</dict>
"#,
    after: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudKit</string>
    </array>
    <key>com.apple.developer.icloud-container-identifiers</key>
    <array>
        <string>iCloud.dev.example.notes</string>
    </array>
</dict>
"#,
    finding: "error[doctor.container-missing]: NotesMac/NotesMac.entitlements: NotesMac: the entitlements name no iCloud container.
  The app has no container to sync with, so every CloudKit call fails.
  Fix: Pick or add a container under iCloud in the target's Signing & Capabilities.
  Apple calls this: iCloud Container Identifiers Entitlement",
};

pub const CONTAINER_MALFORMED: Rule = Rule {
    code: "doctor.container-malformed",
    title: "A container ID that isn't one",
    refuses: "CloudKit refuses to open a container whose ID doesn't start with `iCloud.` or holds anything but letters, digits, dots, hyphens and underscores.",
    why: "Xcode makes every container ID from `iCloud.` and a reverse-DNS name, so any other shape in the entitlements was typed or edited by hand, and no container has that name.",
    language: Language::Plist,
    before: r#"<dict>
    <key>com.apple.developer.icloud-container-identifiers</key>
    <array>
        <string>dev.example.journal</string>
    </array>
</dict>
"#,
    after: r#"<dict>
    <key>com.apple.developer.icloud-container-identifiers</key>
    <array>
        <string>iCloud.dev.example.journal</string>
    </array>
</dict>
"#,
    finding: "error[doctor.container-malformed]: Notes/Notes.entitlements: Notes: the entitlements name the container `dev.example.journal`, which isn't a container ID.
  CloudKit can't open a container by that name, and `sync-bench init` leaves it out of the workflow it writes.
  Fix: Pick the container again under iCloud in the target's Signing & Capabilities, so its ID is `iCloud.` followed by letters, digits, dots, hyphens and underscores.
  Apple calls this: iCloud Container Identifiers Entitlement",
};

pub const PUSH_MISSING: Rule = Rule {
    code: "doctor.push-missing",
    title: "No push notifications entitlement",
    refuses: "CloudKit sends no change notifications to an app without the `aps-environment` entitlement.",
    why: "CloudKit tells an app about another device's change with a silent push, and with no push entitlement the app only learns of it the next time it fetches on its own.",
    language: Language::Plist,
    before: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudKit</string>
    </array>
</dict>
"#,
    after: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudKit</string>
    </array>
    <key>aps-environment</key>
    <string>development</string>
</dict>
"#,
    finding: "error[doctor.push-missing]: Notes/Notes.entitlements: Notes: the entitlements have no `aps-environment` key.
  CloudKit can't tell the app about a change, so another device's edits arrive only when the app next fetches on its own.
  Fix: Add the Push Notifications capability to the target.
  Apple calls this: APS Environment Entitlement",
};

pub const BACKGROUND_MODE_MISSING: Rule = Rule {
    code: "doctor.background-mode-missing",
    title: "No remote notification background mode",
    refuses: "iOS doesn't wake an app for CloudKit's silent pushes unless its background modes include `remote-notification`.",
    why: "A silent push only reaches an app that's running or allowed to be woken for it, so without the mode a change shows up when the app is next opened.",
    language: Language::Plist,
    before: r#"<key>UIBackgroundModes</key>
<array>
    <string>fetch</string>
</array>
"#,
    after: r#"<key>UIBackgroundModes</key>
<array>
    <string>fetch</string>
    <string>remote-notification</string>
</array>
"#,
    finding: "error[doctor.background-mode-missing]: Notes/Info.plist: Notes: the app's background modes don't include `remote-notification`.
  A change from another device can't wake the app, so it shows up only after the app is next opened.
  Fix: Tick Remote notifications under Background Modes in the target's Signing & Capabilities.
  Apple calls this: UIBackgroundModes",
};

pub const CONTAINER_UNLISTED: Rule = Rule {
    code: "doctor.container-unlisted",
    title: "A container the entitlements don't list",
    refuses: "CloudKit refuses every call to a container that isn't in the app's iCloud container identifiers entitlement.",
    why: "An app may only open the containers it's entitled to, so a container named in code or in the Info.plist has to match one the entitlements list.",
    language: Language::Swift,
    before: r#"// The entitlements list iCloud.dev.example.notes.
let container = CKContainer(identifier: "iCloud.dev.example.other")
"#,
    after: r#"// The entitlements list iCloud.dev.example.notes.
let container = CKContainer(identifier: "iCloud.dev.example.notes")
"#,
    finding: "error[doctor.container-unlisted]: Notes/Sync.swift:4: the code names the container `iCloud.dev.example.other`, which no target's entitlements list.
  Opening a container the app isn't entitled to fails, so nothing syncs.
  Fix: Add `iCloud.dev.example.other` to the app target's iCloud containers, or use one it lists: `iCloud.dev.example.notes`.
  Apple calls this: iCloud Container Identifiers Entitlement",
};

pub const ICLOUD_ENVIRONMENT_NOT_PRODUCTION: Rule = Rule {
    code: "build.icloud-environment-not-production",
    title: "A build signed for iCloud's Development environment",
    refuses: "App Store Connect refuses an upload whose iCloud environment entitlement isn't `Production`.",
    why: "Development and Production are separate databases in one container, and every user's data is in Production, so a build that syncs with Development sees none of it.",
    language: Language::Plist,
    before: r#"<key>com.apple.developer.icloud-container-environment</key>
<string>Development</string>
"#,
    after: r#"<key>com.apple.developer.icloud-container-environment</key>
<string>Production</string>
"#,
    finding: "error[build.icloud-environment-not-production]: Notes/Notes.entitlements: Notes: The build's iCloud environment entitlement is `Development`, not `Production`.
  App Store Connect refuses the upload, and a Mac build shipped outside the store syncs with Development, apart from every user on Production.
  Fix: Set `com.apple.developer.icloud-container-environment` to `Production` in the app's entitlements, or export the archive with `iCloudContainerEnvironment` set to `Production`.
  Apple calls this: iCloud Container Environment",
};

pub const ICLOUD_ENVIRONMENT_UNSET: Rule = Rule {
    code: "build.icloud-environment-unset",
    title: "A build that doesn't name its iCloud environment",
    refuses: "Nothing is refused yet: with no iCloud environment entitlement, how the build is signed decides which environment it syncs with.",
    why: "A build signed for distribution uses Production and any other uses Development, so a build passed around outside the store can sync with Development without anyone noticing.",
    language: Language::Plist,
    before: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudKit</string>
    </array>
</dict>
"#,
    after: r#"<dict>
    <key>com.apple.developer.icloud-services</key>
    <array>
        <string>CloudKit</string>
    </array>
    <key>com.apple.developer.icloud-container-environment</key>
    <string>Production</string>
</dict>
"#,
    finding: "note[build.icloud-environment-unset]: NotesMac/NotesMac.entitlements: NotesMac: The build doesn't name its iCloud environment.
  Its signing decides instead: Production when signed for distribution, Development otherwise.
  Fix: Set `com.apple.developer.icloud-container-environment` to `Production` in the app's entitlements, so the build says which environment it syncs with.
  Apple calls this: iCloud Container Environment",
};

pub const RULES: &[&Rule] = &[
    &UNIQUE_CONSTRAINT,
    &ATTRIBUTE_REQUIRED_WITHOUT_DEFAULT,
    &RELATIONSHIP_REQUIRED,
    &RELATIONSHIP_DENY_DELETE,
    &RELATIONSHIP_WITHOUT_INVERSE,
    &ICLOUD_MISSING,
    &CLOUDKIT_MISSING,
    &CONTAINER_MISSING,
    &CONTAINER_MALFORMED,
    &PUSH_MISSING,
    &BACKGROUND_MODE_MISSING,
    &CONTAINER_UNLISTED,
    &ICLOUD_ENVIRONMENT_NOT_PRODUCTION,
    &ICLOUD_ENVIRONMENT_UNSET,
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use expect_test::{expect, expect_file};
    use serde_json::Value;

    use super::{RULES, find};

    const GOLDEN_OUTPUTS: [&str; 3] = [
        include_str!("../../model-lint/fixtures/broken.lint.txt"),
        include_str!("../../project-doctor/fixtures/broken.doctor.txt"),
        include_str!("../../project-doctor/fixtures/no-icloud.doctor.txt"),
    ];

    #[test]
    fn finds_a_rule_by_its_code_slug_or_bare_name() {
        for query in [
            "lint.unique-constraint",
            "lint-unique-constraint",
            "unique-constraint",
            " LINT.UNIQUE-CONSTRAINT ",
        ] {
            assert_eq!(
                find(query).map(|rule| rule.code),
                Some("lint.unique-constraint"),
                "{query}"
            );
        }

        assert!(find("unique").is_none());
    }

    #[test]
    fn renders_as_sentences_with_the_fix_and_the_finding() {
        let rule = find("push-missing").unwrap_or_else(|| panic!("no push-missing rule"));

        expect![[r#"
            No push notifications entitlement (doctor.push-missing): CloudKit sends no change notifications to an app without the `aps-environment` entitlement.
              Why: CloudKit tells an app about another device's change with a silent push, and with no push entitlement the app only learns of it the next time it fetches on its own.

            Before:
                <dict>
                    <key>com.apple.developer.icloud-services</key>
                    <array>
                        <string>CloudKit</string>
                    </array>
                </dict>

            After:
                <dict>
                    <key>com.apple.developer.icloud-services</key>
                    <array>
                        <string>CloudKit</string>
                    </array>
                    <key>aps-environment</key>
                    <string>development</string>
                </dict>

            The finding:
            error[doctor.push-missing]: Notes/Notes.entitlements: Notes: the entitlements have no `aps-environment` key.
              CloudKit can't tell the app about a change, so another device's edits arrive only when the app next fetches on its own.
              Fix: Add the Push Notifications capability to the target.
              Apple calls this: APS Environment Entitlement

            More: https://syncbench.dev/rules/doctor-push-missing
        "#]].assert_eq(&rule.to_text());
    }

    #[test]
    fn every_rule_is_whole_and_unique() {
        let mut codes = HashSet::new();

        for rule in RULES {
            let code = rule.code;

            assert!(codes.insert(code), "{code} is listed twice");
            assert_ne!(rule.before, rule.after, "{code}'s before and after match");
            for (part, text) in [("refuses", rule.refuses), ("why", rule.why)] {
                assert!(text.ends_with('.'), "{code}'s {part} isn't a sentence");
                assert!(
                    !text.contains(['\u{2014}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}']),
                    "{code}'s {part} has an em dash or a curly quote"
                );
            }
        }
    }

    /// The page shows a finding as the CLI prints it, so each one has to appear word for word, with
    /// its link, in a golden output the commands' own tests hold them to.
    #[test]
    fn every_finding_is_one_a_command_prints() {
        for rule in RULES {
            let printed = format!("{}\n  More: {}\n", rule.finding, rule.page_url());
            let is_printed = GOLDEN_OUTPUTS
                .iter()
                .any(|output| output.contains(&printed));

            assert!(
                is_printed,
                "{} isn't in a golden output:\n{printed}",
                rule.code
            );
        }
    }

    /// The site builds a page per rule from this file, so a rule added or reworded here fails this
    /// test until the file is regenerated with `UPDATE_EXPECT=1`.
    #[test]
    fn the_site_pages_match_the_catalogue() {
        let rules: Vec<Value> = RULES.iter().map(|rule| rule.to_value()).collect();
        let document = Value::Array(rules);

        expect_file!["../../../site/src/data/rules.json"].assert_eq(&format!("{document:#}\n"));
    }
}
