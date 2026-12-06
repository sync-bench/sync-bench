//! Every `CKError.Code` in plain words: what it means, why it happens and what to do. One
//! catalogue serves `sync-bench explain`, its MCP tool and the site's page per error, so the three
//! can't disagree.

mod catalogue;

use serde_json::{Value, json};
use sync_bench_kit::{Error, ErrorCode, SCHEMA_VERSION, SITE};

pub use catalogue::CATALOGUE;

/// A document a claim in the catalogue rests on.
#[derive(Debug)]
pub struct Source {
    pub title: &'static str,
    pub url: &'static str,
}

/// Apple's CKSyncEngine documentation lists the transient errors the engine retries by itself.
const SYNC_ENGINE: Source = Source {
    title: "Apple, CKSyncEngine, Error Handling",
    url: "https://developer.apple.com/documentation/cloudkit/cksyncengine-5sie5",
};

/// One `CKError.Code`. Every claim in `means`, `why` and `next` comes from Apple's page for the
/// code, which carries the same text as `CKError.h` in the SDK, or from one of `sources`.
#[derive(Debug)]
pub struct CloudKitError {
    /// The raw value, as it appears in an error's description: `(25/2035)` is code 25.
    pub code: u16,
    /// The Swift case name.
    pub name: &'static str,
    pub means: &'static str,
    pub why: &'static str,
    pub next: &'static str,
    /// On the list of errors CKSyncEngine retries for the app.
    pub engine_retries: bool,
    /// Apple marks the code deprecated, and current systems never return it.
    pub deprecated: bool,
    /// A published guide on the site that covers the error in depth.
    pub guide: Option<&'static str>,
    pub sources: &'static [Source],
}

impl CloudKitError {
    pub fn swift_name(&self) -> String {
        format!("CKError.Code.{}", self.name)
    }

    pub fn objc_name(&self) -> String {
        let mut chars = self.name.chars();
        let first = chars.next().map(|c| c.to_ascii_uppercase());

        format!("CKError{}{}", first.unwrap_or_default(), chars.as_str())
    }

    /// The page's path segment: `quotaExceeded` becomes `quota-exceeded`.
    pub fn slug(&self) -> String {
        let mut slug = String::new();
        for c in self.name.chars() {
            if c.is_ascii_uppercase() {
                slug.push('-');
            }
            slug.push(c.to_ascii_lowercase());
        }

        slug
    }

    pub fn apple_url(&self) -> String {
        format!(
            "https://developer.apple.com/documentation/cloudkit/ckerror/code/{}",
            self.name.to_ascii_lowercase()
        )
    }

    pub fn page_url(&self) -> String {
        format!("{SITE}/errors/{}", self.slug())
    }

    fn all_sources(&self) -> Vec<(String, String)> {
        let apple = (format!("Apple, {}", self.swift_name()), self.apple_url());
        let engine = self
            .engine_retries
            .then(|| (SYNC_ENGINE.title.to_owned(), SYNC_ENGINE.url.to_owned()));
        let others = self
            .sources
            .iter()
            .map(|source| (source.title.to_owned(), source.url.to_owned()));

        std::iter::once(apple).chain(engine).chain(others).collect()
    }

    pub fn to_value(&self) -> Value {
        let sources: Vec<Value> = self
            .all_sources()
            .into_iter()
            .map(|(title, url)| json!({ "title": title, "url": url }))
            .collect();

        json!({
            "code": self.code,
            "name": self.name,
            "swift": self.swift_name(),
            "objc": self.objc_name(),
            "slug": self.slug(),
            "means": self.means,
            "why": self.why,
            "next": self.next,
            "engineRetries": self.engine_retries,
            "deprecated": self.deprecated,
            "guide": self.guide.map(|path| format!("{SITE}{path}")),
            "page": self.page_url(),
            "sources": sources,
        })
    }

    pub fn to_text(&self) -> String {
        let deprecated = if self.deprecated {
            "\n  Deprecated: Apple says current systems never return it."
        } else {
            ""
        };
        let engine = if self.engine_retries {
            "\n  CKSyncEngine retries this one by itself."
        } else {
            ""
        };
        let guide = self
            .guide
            .map(|path| format!("\n  Guide: {SITE}{path}"))
            .unwrap_or_default();

        format!(
            "{} ({}): {}{deprecated}\n  Why: {}\n  Next: {}{engine}{guide}\n  Apple: {}\n  More: {}\n",
            self.swift_name(),
            self.code,
            self.means,
            self.why,
            self.next,
            self.apple_url(),
            self.page_url(),
        )
    }

    pub fn to_json(&self) -> String {
        let document = json!({
            "schemaVersion": SCHEMA_VERSION,
            "explanation": self.to_value(),
        });

        format!("{document:#}\n")
    }
}

/// Finds an error by its number, `25`, the code pair a description prints, `25/2035`, or any
/// spelling of its name: `quotaExceeded`, `.quotaExceeded`, `CKError.Code.quotaExceeded`,
/// `CKErrorQuotaExceeded` or `quota-exceeded`, in any case.
pub fn explain(query: &str) -> Result<&'static CloudKitError, Error> {
    let trimmed = query.trim().trim_matches(|c| c == '(' || c == ')');
    let number = trimmed.split('/').next().unwrap_or_default();

    let found = match number.parse::<u16>() {
        Ok(code) => CATALOGUE.iter().find(|error| error.code == code),
        Err(_) => {
            let name = normalized_name(trimmed);
            CATALOGUE
                .iter()
                .find(|error| error.name.eq_ignore_ascii_case(&name))
        }
    };

    found.ok_or_else(|| Error::new(ErrorCode::ExplainUnknownError, query))
}

fn normalized_name(query: &str) -> String {
    let lower = query.to_ascii_lowercase();
    let unprefixed = ["ckerror.code.", "ckerrorcode", "ckerror.", "ckerror", "."]
        .iter()
        .find_map(|prefix| lower.strip_prefix(prefix))
        .unwrap_or(&lower);

    unprefixed
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use expect_test::{expect, expect_file};
    use serde_json::Value;
    use sync_bench_kit::ErrorCode;

    use super::{CATALOGUE, explain};

    fn code_of(query: &str) -> Option<u16> {
        explain(query).ok().map(|error| error.code)
    }

    #[test]
    fn finds_an_error_by_any_spelling_of_its_code_or_name() {
        for query in [
            "25",
            "(25/2035)",
            "quotaExceeded",
            ".quotaExceeded",
            "CKError.Code.quotaExceeded",
            "CKErrorQuotaExceeded",
            "CKErrorCodeQuotaExceeded",
            "quota-exceeded",
            "QUOTA_EXCEEDED",
        ] {
            assert_eq!(code_of(query), Some(25), "{query}");
        }
    }

    #[test]
    fn an_unknown_code_or_name_could_not_explain() {
        for query in ["0", "999", "quota", ""] {
            let error = explain(query).err();

            assert_eq!(
                error.map(|error| error.code),
                Some(ErrorCode::ExplainUnknownError),
                "{query}"
            );
        }
    }

    #[test]
    fn every_entry_is_whole_and_unique() {
        let mut codes = HashSet::new();
        let mut names = HashSet::new();

        for error in CATALOGUE {
            let name = error.name;

            assert!(codes.insert(error.code), "{name}'s code is used twice");
            assert!(names.insert(name), "{name} is listed twice");
            for (part, text) in [
                ("means", error.means),
                ("why", error.why),
                ("next", error.next),
            ] {
                assert!(text.ends_with('.'), "{name}'s {part} isn't a sentence");
                assert!(
                    !text.contains(['\u{2014}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}']),
                    "{name}'s {part} has an em dash or a curly quote"
                );
            }
        }
    }

    #[test]
    fn renders_as_sentences() {
        let error = explain("25").unwrap_or_else(|error| panic!("{}", error.to_text()));

        expect![[r#"
            CKError.Code.quotaExceeded (25): Saving a record went over a storage quota.
              Why: Whose storage is full depends on the database: in the private database it's the user's iCloud, in the shared database it's the zone owner's, and in the public database it's your app's container.
              Next: In the private database, tell the user to manage their storage in iCloud settings, and stop resending until a save goes through. In the public database, check the container's storage in CloudKit Console.
              Apple: https://developer.apple.com/documentation/cloudkit/ckerror/code/quotaexceeded
              More: https://syncbench.dev/errors/quota-exceeded
        "#]]
        .assert_eq(&error.to_text());
    }

    /// The site builds a page per error from this file, so an entry added or reworded here fails
    /// this test until the file is regenerated with `UPDATE_EXPECT=1`.
    #[test]
    fn the_site_pages_match_the_catalogue() {
        let errors: Vec<Value> = CATALOGUE.iter().map(|error| error.to_value()).collect();
        let document = Value::Array(errors);

        expect_file!["../../../site/src/data/errors.json"].assert_eq(&format!("{document:#}\n"));
    }
}
