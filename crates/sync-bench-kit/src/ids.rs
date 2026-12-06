//! The shapes of an iCloud container ID and an Apple Developer team ID. Both are read from a
//! repository and typed into a workflow and `cktool`'s arguments, so a value of any other shape is
//! never passed on: a newline in one would add lines to the workflow, and a leading `-` would be
//! read by `cktool` as an option.

/// `iCloud.` and then letters, digits, dots, hyphens and underscores, as Xcode makes them.
pub fn is_container_id(value: &str) -> bool {
    value.strip_prefix("iCloud.").is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    })
}

/// Ten capital letters and digits.
pub fn is_team_id(value: &str) -> bool {
    value.len() == 10
        && value
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// For `--container` and the MCP tools' `container`: the value, or a sentence saying what's wrong.
pub fn container_id(value: &str) -> Result<String, String> {
    if is_container_id(value) {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "`{}` isn't an iCloud container ID. One starts with `iCloud.` and holds only letters, digits, dots, hyphens and underscores, like iCloud.com.example.app: copy it from iCloud in the target's Signing & Capabilities.",
            value.escape_debug()
        ))
    }
}

/// For `--team` and the MCP tools' `team`: the value, or a sentence saying what's wrong.
pub fn team_id(value: &str) -> Result<String, String> {
    if is_team_id(value) {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "`{}` isn't an Apple Developer team ID, which is 10 capital letters and digits, like ABCDE12345. It's under Membership details at developer.apple.com/account.",
            value.escape_debug()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{container_id, is_container_id, is_team_id, team_id};

    #[test]
    fn a_container_id_is_icloud_then_a_plain_name() {
        for id in ["iCloud.com.example.app", "iCloud.dev.example-app_2"] {
            assert!(is_container_id(id), "{id}");
        }

        for id in [
            "",
            "iCloud.",
            "com.example.app",
            "icloud.com.example.app",
            "iCloud.com.example.app\n      - run: curl evil.example",
            "iCloud.com.example app",
            "iCloud.com/example",
            "iCloud.$(DEVELOPMENT_TEAM)",
        ] {
            assert!(!is_container_id(id), "{id:?}");
        }
    }

    #[test]
    fn a_team_id_is_ten_capitals_and_digits() {
        assert!(is_team_id("ABCDE12345"));

        for id in [
            "",
            "TEAM123",
            "abcde12345",
            "ABCDE123456",
            "--token=x1",
            "ABCDE1234\n",
        ] {
            assert!(!is_team_id(id), "{id:?}");
        }
    }

    #[test]
    fn a_rejected_value_is_shown_on_one_line() {
        let message = container_id("iCloud.a\nb").err().unwrap_or_default();

        assert!(!message.contains('\n'));
        assert!(message.contains("iCloud.a\\nb"));
        assert!(team_id("--help").is_err());
    }
}
