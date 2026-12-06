# Broken Sync

A made-up SwiftData app with one of each mistake the free CLI catches, so every command can be tried
on something that fails before it's pointed at a real app. Each mistake is marked in the source
with a `Finding:` comment naming the finding it causes, and a test fails if a marked mistake isn't
found or a finding isn't marked. The container, `iCloud.dev.syncbench.broken-sync`, doesn't exist.

Run from this folder:

```sh
sync-bench lint .
sync-bench doctor .
sync-bench schema check --app Schema.ckdb --production Production.ckdb
sync-bench schema plan --development Schema.ckdb --production Production.ckdb
```

`Schema.ckdb` stands for the schema file the app ships, and `Production.ckdb` for an export of
Production deployed before the app's last field was added. What each command prints is in
`outputs/`, held there by the CLI's tests.
