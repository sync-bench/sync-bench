# Schema check recipes for CI beyond GitHub

Run the schema check on any CI with a Mac. On GitHub, use the Action in `actions/schema-check/`
instead.

**Every recipe calls `check.sh`.** It installs sync-bench and runs the check, so a recipe only says
where the container, the token and the build come from. Copy it into your repository beside the
recipe for your CI. It downloads the release it names and runs it only if it matches the checksum
published with that release, and the token stays out of the download's environment.

**It runs on a Mac.** The check reads the container through `xcrun cktool`, which ships with Xcode.

**The token is a CloudKit management token**, created in the CloudKit Console for the container's
team and kept as the CI's secret, never in the file.

**Check the archive before it uploads.** Xcode Cloud's recipe does this on every archive. On the
others, pass the archive the step before the upload, and the job fails when the build's iCloud
environment entitlement isn't Production.

**A check that couldn't run fails the step too**, like one whose token was refused, so a broken
setup never passes as a clean schema.
