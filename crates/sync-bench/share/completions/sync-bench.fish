# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_sync_bench_global_optspecs
    string join \n h/help V/version
end

function __fish_sync_bench_needs_command
    # Figure out if the current invocation already has a command.
    set -l cmd (commandline -opc)
    set -e cmd[1]
    argparse -s (__fish_sync_bench_global_optspecs) -- $cmd 2>/dev/null
    or return
    if set -q argv[1]
        # Also print the command, so this can be used to figure out what it is.
        echo $argv[1]
        return 1
    end
    return 0
end

function __fish_sync_bench_using_subcommand
    set -l cmd (__fish_sync_bench_needs_command)
    test -z "$cmd"
    and return 1
    contains -- $cmd[1] $argv
end

complete -c sync-bench -n "__fish_sync_bench_needs_command" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -s V -l version -d 'Print version'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "init" -d 'Set an app up for Sync Bench: the CI step, the agent skill and an AGENTS.md section'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "schema" -d 'Check a CloudKit schema against Production, or plan a deploy to it'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "lint" -d 'Fail on SwiftData models and Core Data model files that CloudKit sync refuses'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "doctor" -d 'Fail when an Xcode project\'s setup is missing something iCloud sync needs'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "explain" -d 'Say what a CloudKit error means, why it happens and what to do about it, or what a lint or doctor rule catches and how to fix it'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "lab" -d 'Run the simulated iCloud\'s failure catalogue and the app\'s own cases through the Swift package\'s tests, and say which held on each seed'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "recording" -d 'Read a recording of what real iCloud did, written by Sync Bench\'s probe'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "mcp" -d 'Serve every command as an MCP tool on stdin and stdout'
complete -c sync-bench -n "__fish_sync_bench_needs_command" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand init" -l force -d 'Replace files that exist. A Sync Bench section already in AGENTS.md is kept even so'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand init" -l dry-run -d 'Print what would be written, and write nothing'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand init" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand init" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and not __fish_seen_subcommand_from check plan help" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and not __fish_seen_subcommand_from check plan help" -f -a "check" -d 'Fail when Production lacks a type or field the app saves, or can\'t take a change'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and not __fish_seen_subcommand_from check plan help" -f -a "plan" -d 'Show what deploying Development to Production would change, and which changes are permanent'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and not __fish_seen_subcommand_from check plan help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l container -d 'The iCloud container to read Development and Production from, through `xcrun cktool`. The token comes from SYNC_BENCH_CKTOOL_TOKEN, or else cktool\'s keychain' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l team -d 'The Apple Developer team the container belongs to' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l app -d 'The schema file the app ships with. What it declares and Production lacks is an error' -r -F
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l development -d 'An export of Development, for an app that ships no schema file' -r -F
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l production -d 'An export of Production' -r -F
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l build -d 'A signed .xcarchive or .app about to be uploaded. Its iCloud environment entitlement must say Production' -r -F
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l format -d 'How to print the report: text, json, xcode, a line per finding for Xcode\'s issue navigator from a Run Script build phase, or github, the text with an annotation per finding for a GitHub Actions step' -r -f -a "text\t''
json\t''
xcode\t''
github\t''"
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from check" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from plan" -l container -d 'The iCloud container to read Development and Production from, through `xcrun cktool`. The token comes from SYNC_BENCH_CKTOOL_TOKEN, or else cktool\'s keychain' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from plan" -l team -d 'The Apple Developer team the container belongs to' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from plan" -l development -d 'An export of Development' -r -F
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from plan" -l production -d 'An export of Production' -r -F
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from plan" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from plan" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from help" -f -a "check" -d 'Fail when Production lacks a type or field the app saves, or can\'t take a change'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from help" -f -a "plan" -d 'Show what deploying Development to Production would change, and which changes are permanent'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand schema; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lint" -l format -d 'How to print the report: text, json, xcode, a line per finding for Xcode\'s issue navigator from a Run Script build phase, or github, the text with an annotation per finding for a GitHub Actions step' -r -f -a "text\t''
json\t''
xcode\t''
github\t''"
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lint" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lint" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand doctor" -l format -d 'How to print the report: text, json, xcode, a line per finding for Xcode\'s issue navigator from a Run Script build phase, or github, the text with an annotation per finding for a GitHub Actions step' -r -f -a "text\t''
json\t''
xcode\t''
github\t''"
complete -c sync-bench -n "__fish_sync_bench_using_subcommand doctor" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand doctor" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand explain" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand explain" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lab" -l scheme -d 'Run the tests in an Xcode project with `xcodebuild test` and this scheme, rather than a Swift package\'s with `swift test`' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lab" -l destination -d 'Where `xcodebuild` runs the tests, as its `-destination` takes it, like \'platform=iOS Simulator,name=iPhone 17\'. Needed for an iOS scheme' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lab" -l case -d 'Run only the case with this name, as a failure\'s replay command names it' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lab" -l seed -d 'Run every case on this seed only, instead of seeds drawn fresh' -r
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lab" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand lab" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand recording; and not __fish_seen_subcommand_from summarize help" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand recording; and not __fish_seen_subcommand_from summarize help" -f -a "summarize" -d 'Say per scenario and device what iCloud did, in plain sentences, and what each device ended up holding'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand recording; and not __fish_seen_subcommand_from summarize help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand recording; and __fish_seen_subcommand_from summarize" -l json -d 'Print JSON for agents and CI'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand recording; and __fish_seen_subcommand_from summarize" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand recording; and __fish_seen_subcommand_from help" -f -a "summarize" -d 'Say per scenario and device what iCloud did, in plain sentences, and what each device ended up holding'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand recording; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand mcp" -s h -l help -d 'Print help'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "init" -d 'Set an app up for Sync Bench: the CI step, the agent skill and an AGENTS.md section'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "schema" -d 'Check a CloudKit schema against Production, or plan a deploy to it'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "lint" -d 'Fail on SwiftData models and Core Data model files that CloudKit sync refuses'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "doctor" -d 'Fail when an Xcode project\'s setup is missing something iCloud sync needs'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "explain" -d 'Say what a CloudKit error means, why it happens and what to do about it, or what a lint or doctor rule catches and how to fix it'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "lab" -d 'Run the simulated iCloud\'s failure catalogue and the app\'s own cases through the Swift package\'s tests, and say which held on each seed'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "recording" -d 'Read a recording of what real iCloud did, written by Sync Bench\'s probe'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "mcp" -d 'Serve every command as an MCP tool on stdin and stdout'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and not __fish_seen_subcommand_from init schema lint doctor explain lab recording mcp help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and __fish_seen_subcommand_from schema" -f -a "check" -d 'Fail when Production lacks a type or field the app saves, or can\'t take a change'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and __fish_seen_subcommand_from schema" -f -a "plan" -d 'Show what deploying Development to Production would change, and which changes are permanent'
complete -c sync-bench -n "__fish_sync_bench_using_subcommand help; and __fish_seen_subcommand_from recording" -f -a "summarize" -d 'Say per scenario and device what iCloud did, in plain sentences, and what each device ended up holding'
