//! Reads a signed Apple app build, an `.xcarchive` or an `.app`, and checks the iCloud environment
//! its entitlements name before it's uploaded.

use std::path::{Path, PathBuf};

use plist::{Dictionary, Value};
use sync_bench_kit::{Error, ErrorCode, Finding, Report, Severity, rules};

const ENVIRONMENT_KEY: &str = "com.apple.developer.icloud-container-environment";
const ENVIRONMENT_TERM: &str = "iCloud Container Environment";

/// The code signature holds the entitlements as an XML plist behind this magic and a big-endian
/// length that counts the header. They're found by scanning the executable for it rather than by
/// walking its load commands, and a match whose bytes don't parse is a coincidence in the code.
const ENTITLEMENTS_BLOB_MAGIC: [u8; 4] = [0xfa, 0xde, 0x71, 0x71];
const BLOB_HEADER_LENGTH: usize = 8;

type Cause = Box<dyn std::error::Error + Send + Sync>;

/// What a signed build's entitlements say about iCloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    /// `None` when the build doesn't set the environment entitlement.
    pub environment: Option<String>,
}

pub fn read(path: &Path) -> Result<Build, Error> {
    let subject = path.display().to_string();

    let bytes = executable(path)
        .and_then(|executable| Ok(std::fs::read(executable)?))
        .map_err(|cause| Error::new(ErrorCode::BuildUnreadable, &subject).with_cause(cause))?;

    let entitlements = embedded_entitlements(&bytes)
        .ok_or_else(|| Error::new(ErrorCode::BuildEntitlementsMissing, subject))?;

    let environment = entitlements
        .get(ENVIRONMENT_KEY)
        .and_then(Value::as_string)
        .map(str::to_owned);

    Ok(Build { environment })
}

/// A build is ready to upload when it names Production. One that names nothing is a note, because
/// its signing still decides.
pub fn check(build: &Build) -> Report {
    match build.environment.as_deref() {
        Some("Production") => Report {
            summary: "The build is signed for iCloud's Production environment.".into(),
            findings: vec![],
        },
        Some(environment) => Report {
            summary: format!(
                "The build is signed for iCloud's {environment} environment, not Production."
            ),
            findings: vec![environment_not_production(environment)],
        },
        None => Report {
            summary: "The build doesn't name its iCloud environment.".into(),
            findings: vec![environment_unset()],
        },
    }
}

fn environment_not_production(environment: &str) -> Finding {
    Finding {
        code: rules::ICLOUD_ENVIRONMENT_NOT_PRODUCTION.code,
        severity: Severity::Error,
        what: format!(
            "The build's iCloud environment entitlement is `{environment}`, not `Production`."
        ),
        breaks: "App Store Connect refuses the upload, and a Mac build shipped outside the store syncs with Development, apart from every user on Production.".into(),
        fix: format!(
            "Set `{ENVIRONMENT_KEY}` to `Production` in the app's entitlements, or export the archive with `iCloudContainerEnvironment` set to `Production`."
        ),
        apple_term: Some(ENVIRONMENT_TERM),
        location: None,
    }
}

fn environment_unset() -> Finding {
    Finding {
        code: rules::ICLOUD_ENVIRONMENT_UNSET.code,
        severity: Severity::Note,
        what: "The build doesn't name its iCloud environment.".into(),
        breaks: "Its signing decides instead: Production when signed for distribution, Development otherwise.".into(),
        fix: format!(
            "Set `{ENVIRONMENT_KEY}` to `Production` in the app's entitlements, so the build says which environment it syncs with."
        ),
        apple_term: Some(ENVIRONMENT_TERM),
        location: None,
    }
}

fn executable(path: &Path) -> Result<PathBuf, Cause> {
    let app = app_bundle(path)?;

    let mac_contents = app.join("Contents");
    let is_mac_app = mac_contents.join("Info.plist").is_file();
    let (info_plist, executables) = if is_mac_app {
        (mac_contents.join("Info.plist"), mac_contents.join("MacOS"))
    } else {
        (app.join("Info.plist"), app)
    };

    let info = Value::from_file(&info_plist)?;
    let name = info
        .as_dictionary()
        .and_then(|info| info.get("CFBundleExecutable"))
        .and_then(Value::as_string)
        .ok_or_else(|| format!("{} names no CFBundleExecutable", info_plist.display()))?;

    Ok(executables.join(name))
}

/// Xcode puts an archive's app, iOS or macOS, in `Products/Applications`.
fn app_bundle(path: &Path) -> Result<PathBuf, Cause> {
    let is_archive = path
        .extension()
        .is_some_and(|extension| extension == "xcarchive");

    if !is_archive {
        return Ok(path.to_owned());
    }

    let applications = path.join("Products/Applications");

    for entry in std::fs::read_dir(&applications)? {
        let entry = entry?.path();
        let is_app = entry
            .extension()
            .is_some_and(|extension| extension == "app");

        if is_app {
            return Ok(entry);
        }
    }

    Err(format!("no .app in {}", applications.display()).into())
}

fn embedded_entitlements(executable: &[u8]) -> Option<Dictionary> {
    executable
        .windows(ENTITLEMENTS_BLOB_MAGIC.len())
        .enumerate()
        .filter(|(_, window)| *window == ENTITLEMENTS_BLOB_MAGIC)
        .find_map(|(start, _)| entitlements_blob(executable, start))
}

fn entitlements_blob(executable: &[u8], start: usize) -> Option<Dictionary> {
    let length =
        executable.get(start + ENTITLEMENTS_BLOB_MAGIC.len()..start + BLOB_HEADER_LENGTH)?;
    let end = start + usize::try_from(u32::from_be_bytes(length.try_into().ok()?)).ok()?;
    let xml = executable.get(start + BLOB_HEADER_LENGTH..end)?;

    Value::from_reader_xml(xml).ok()?.into_dictionary()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sync_bench_kit::ErrorCode;

    use super::{Build, embedded_entitlements, read};

    fn environment_of(fixture: &str) -> Option<String> {
        match read(&Path::new("fixtures").join(fixture)) {
            Ok(Build { environment }) => environment,
            Err(error) => panic!("couldn't read {fixture}: {error}"),
        }
    }

    #[test]
    fn reads_the_environment_from_an_ios_archive() {
        assert_eq!(
            environment_of("production.xcarchive").as_deref(),
            Some("Production")
        );
    }

    #[test]
    fn reads_the_environment_from_a_mac_app() {
        assert_eq!(
            environment_of("development/Example.app").as_deref(),
            Some("Development")
        );
    }

    #[test]
    fn a_build_without_the_entitlement_has_no_environment() {
        assert_eq!(environment_of("unset/Example.app"), None);
    }

    #[test]
    fn a_missing_build_is_unreadable() {
        let error = read(Path::new("fixtures/missing.xcarchive")).err();

        assert_eq!(
            error.map(|error| error.code),
            Some(ErrorCode::BuildUnreadable)
        );
    }

    #[test]
    fn an_unsigned_executable_has_no_entitlements() {
        let magic_without_a_plist = [
            0, 0xfa, 0xde, 0x71, 0x71, 0, 0, 0, 12, b'x', b'y', b'z', b'!',
        ];

        assert_eq!(embedded_entitlements(&magic_without_a_plist), None);
        assert_eq!(embedded_entitlements(b"no signature here"), None);
    }
}
