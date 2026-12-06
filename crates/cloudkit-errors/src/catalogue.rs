use crate::{CloudKitError, Source};

const SAMPLE_SYNC_ENGINE: Source = Source {
    title: "Apple, sample-cloudkit-sync-engine, SyncedDatabase.swift",
    url: "https://github.com/apple/sample-cloudkit-sync-engine",
};

const PARTIAL_ERRORS: Source = Source {
    title: "Apple, CKError.partialErrorsByItemID",
    url: "https://developer.apple.com/documentation/cloudkit/ckerror/partialerrorsbyitemid",
};

const RETRY_AFTER: Source = Source {
    title: "Apple, CKError.retryAfterSeconds",
    url: "https://developer.apple.com/documentation/cloudkit/ckerror/retryafterseconds",
};

const fn entry(code: u16, name: &'static str) -> CloudKitError {
    CloudKitError {
        code,
        name,
        means: "",
        why: "",
        next: "",
        engine_retries: false,
        deprecated: false,
        guide: None,
        sources: &[],
    }
}

/// In code order. Where Apple's documentation gives no cause or no next step, the entry says so
/// rather than guess.
pub const CATALOGUE: &[CloudKitError] = &[
    CloudKitError {
        means: "CloudKit hit an error inside itself that it can't recover from.",
        why: "Apple calls it nonrecoverable and gives no cause beyond that.",
        next: "File a bug report with Apple that includes the error log, as Apple's documentation asks.",
        ..entry(1, "internalError")
    },
    CloudKitError {
        means: "An operation finished, but some of its items failed.",
        why: "Each failed item has its own error. In a custom zone a batch saves all or nothing, so the items that were fine come back as batchRequestFailed.",
        next: "Read the per-item errors in partialErrorsByItemID and handle each failed item by its own code.",
        sources: &[PARTIAL_ERRORS],
        ..entry(2, "partialFailure")
    },
    CloudKitError {
        means: "The device has no network.",
        why: "There's no connection, so the request never reached CloudKit.",
        next: "Wait for the network to come back, then send again. Apple says you can retry at once, with a backoff so the same operation isn't tried over and over.",
        engine_retries: true,
        ..entry(3, "networkUnavailable")
    },
    CloudKitError {
        means: "The device has a network, but CloudKit can't be reached on it.",
        why: "The connection is up, and CloudKit didn't answer through it.",
        next: "Retry with a backoff, so the same operation isn't sent over and over.",
        engine_retries: true,
        ..entry(4, "networkFailure")
    },
    CloudKitError {
        means: "The app used a container that's unknown, or that it isn't allowed to use.",
        why: "The container ID doesn't name a container, or the app isn't entitled to it.",
        next: "Check the container ID in code against the iCloud containers in the app's entitlements. `sync-bench doctor` compares the two.",
        ..entry(5, "badContainer")
    },
    CloudKitError {
        means: "CloudKit is unavailable.",
        why: "Apple gives no cause beyond the service being unavailable.",
        next: "Wait the number of seconds in the error's retry-after value, then try again.",
        engine_retries: true,
        sources: &[RETRY_AFTER],
        ..entry(6, "serviceUnavailable")
    },
    CloudKitError {
        means: "CloudKit is limiting how fast the app can send requests.",
        why: "The app sent more requests than CloudKit will take in a short time.",
        next: "Wait the number of seconds in the error's retry-after value before trying again.",
        engine_retries: true,
        sources: &[RETRY_AFTER],
        ..entry(7, "requestRateLimited")
    },
    CloudKitError {
        means: "The app is missing an entitlement CloudKit needs.",
        why: "The signed app doesn't carry the iCloud entitlement with CloudKit and its container.",
        next: "Turn on iCloud with CloudKit under Signing & Capabilities and pick the container. `sync-bench doctor` checks each target's Release entitlements for this.",
        ..entry(8, "missingEntitlement")
    },
    CloudKitError {
        means: "CloudKit can't authenticate the user.",
        why: "CloudKit couldn't confirm who the user is, so it won't act for them.",
        next: "Check the container's account status and sync once the user is signed in to iCloud.",
        engine_retries: true,
        ..entry(9, "notAuthenticated")
    },
    CloudKitError {
        means: "The user doesn't have permission to save or fetch this data.",
        why: "Usually in the public database: the record type has security roles that leave the user out, or the app is accepting a share the user wasn't invited to.",
        next: "Tell the user they can't do this. Apple calls it nonrecoverable, so don't retry.",
        ..entry(10, "permissionFailure")
    },
    CloudKitError {
        means: "The record doesn't exist on the server.",
        why: "It was never saved there, or it was deleted, possibly from another device.",
        next: "Drop the server copy kept for the record, then save it fresh if the device still has its data, as Apple's sample sync engine does.",
        sources: &[SAMPLE_SYNC_ENGINE],
        ..entry(11, "unknownItem")
    },
    CloudKitError {
        means: "The request held something CloudKit won't accept.",
        why: "The error's userInfo says what. A common cause is a TestFlight or App Store build saving a record type or field that Production's schema lacks, which the server reports as \"Cannot create new type\" or \"Cannot create or modify field\" in the production schema.",
        next: "Read the error's userInfo for the detail. If it names a type or field, deploy the schema to Production. `sync-bench schema check` finds that gap before a release.",
        guide: Some("/guides/cloudkit-schema-production"),
        sources: &[
            Source {
                title: "Apple Developer Forums, thread 110743",
                url: "https://developer.apple.com/forums/thread/110743",
            },
            Source {
                title: "Apple Developer Forums, thread 749729",
                url: "https://developer.apple.com/forums/thread/749729",
            },
        ],
        ..entry(12, "invalidArguments")
    },
    CloudKitError {
        means: "CloudKit cut a query's results short.",
        why: "Apple deprecated the code with the note \"Will not be returned\", from iOS 10 and macOS 10.12.",
        next: "Nothing on a current system. Code that checks for it can drop the check.",
        deprecated: true,
        ..entry(13, "resultsTruncated")
    },
    CloudKitError {
        means: "CloudKit refused a save because the server has a newer version of the record.",
        why: "The record changed on the server after this device last fetched it, so the save would overwrite that change.",
        next: "Merge the changes into the server's copy of the record, which the error's userInfo carries, and save that. Merging into the client or ancestor copy fails again, because those carry the old change tag.",
        ..entry(14, "serverRecordChanged")
    },
    CloudKitError {
        means: "CloudKit rejected the request.",
        why: "Apple calls it nonrecoverable and gives no cause beyond that.",
        next: "Don't retry the same request. Log the error's userInfo and server message to find what CloudKit objected to.",
        ..entry(15, "serverRejectedRequest")
    },
    CloudKitError {
        means: "The system can't find the file behind an asset.",
        why: "An asset points at a file on disk, and there was no file at that path when CloudKit went to read it.",
        next: "Keep an asset's file in place until its save finishes.",
        ..entry(16, "assetFileNotFound")
    },
    CloudKitError {
        means: "An asset's file changed while it was being saved.",
        why: "Something wrote to the file between the save starting and CloudKit reading it.",
        next: "Don't write to an asset's file during a save. Copy it somewhere nothing else writes, and save the copy.",
        ..entry(17, "assetFileModified")
    },
    CloudKitError {
        means: "This version of the app is older than the oldest version CloudKit allows.",
        why: "CloudKit only takes requests from versions of the app at or after a minimum, and this one is older.",
        next: "The user needs to update the app.",
        ..entry(18, "incompatibleVersion")
    },
    CloudKitError {
        means: "The server refused the request because it breaks a unique constraint.",
        why: "Something in the request has to be unique on the server, and the server already has it.",
        next: "Read the error's userInfo for the value that clashed, and save with a different one.",
        ..entry(19, "constraintViolation")
    },
    CloudKitError {
        means: "The operation was cancelled.",
        why: "The app, or the system on its behalf, cancelled it before it finished.",
        next: "Usually nothing. If the work still matters, run it again.",
        ..entry(20, "operationCancelled")
    },
    CloudKitError {
        means: "The change token the app sent has expired.",
        why: "Apple gives no cause beyond the token expiring.",
        next: "Throw the token away and fetch changes again without one, which starts from the beginning.",
        ..entry(21, "changeTokenExpired")
    },
    CloudKitError {
        means: "The whole batch was refused because another item in it failed.",
        why: "In a custom zone a batch saves all or nothing, so one failing item fails the rest with this code.",
        next: "Find the per-item errors that aren't batchRequestFailed, handle those, then send every item in the batch again.",
        sources: &[PARTIAL_ERRORS],
        ..entry(22, "batchRequestFailed")
    },
    CloudKitError {
        means: "The server is too busy to handle an operation on this zone.",
        why: "Other requests are contending for the same zone on the server.",
        next: "Wait the error's retry-after seconds, or a few seconds when it has none, and double the wait each time it happens again.",
        engine_retries: true,
        sources: &[RETRY_AFTER],
        ..entry(23, "zoneBusy")
    },
    CloudKitError {
        means: "The operation can't run in the database it was sent to.",
        why: "It went to the wrong database: for example, a share operation sent to the public database, or a zone created in the shared database.",
        next: "Send the operation to a database that supports it.",
        ..entry(24, "badDatabase")
    },
    CloudKitError {
        means: "Saving a record went over a storage quota.",
        why: "Whose storage is full depends on the database: in the private database it's the user's iCloud, in the shared database it's the zone owner's, and in the public database it's your app's container.",
        next: "In the private database, tell the user to manage their storage in iCloud settings, and stop resending until a save goes through. In the public database, check the container's storage in CloudKit Console.",
        ..entry(25, "quotaExceeded")
    },
    CloudKitError {
        means: "The record zone doesn't exist.",
        why: "It was never created, or it was deleted. When the user reset their encrypted data, the error's userInfo says so under CKErrorUserDidResetEncryptedDataKey.",
        next: "Create the zone again and save the device's records into it, as Apple's sample sync engine does.",
        sources: &[SAMPLE_SYNC_ENGINE],
        ..entry(26, "zoneNotFound")
    },
    CloudKitError {
        means: "The request is bigger than CloudKit allows.",
        why: "Apple's guideline is 400 records or shares per operation and 2 MB per request, not counting assets, and says the server can change its limits at any time.",
        next: "Split the operation in half and send both halves, as Apple says to.",
        ..entry(27, "limitExceeded")
    },
    CloudKitError {
        means: "The user deleted the record zone from the Settings app.",
        why: "The user chose to remove this data from iCloud.",
        next: "Don't recreate the zone and upload the data again without asking the user, since they removed it on purpose.",
        ..entry(28, "userDeletedZone")
    },
    CloudKitError {
        means: "A share has too many participants.",
        why: "CloudKit generally allows at most 100 participants on a share, and Apple says the limit can change.",
        next: "Remove some participants, then try again.",
        ..entry(29, "tooManyParticipants")
    },
    CloudKitError {
        means: "The record is already in a share.",
        why: "A record can be in only one share at a time: it already has a share, its parent has one, or one of its children has one.",
        next: "Use the share that already covers the record.",
        ..entry(30, "alreadyShared")
    },
    CloudKitError {
        means: "CloudKit can't find the record a reference points to.",
        why: "Apple gives no cause beyond the target being missing.",
        next: "Save the target record before the record that points to it, or remove the reference.",
        ..entry(31, "referenceViolation")
    },
    CloudKitError {
        means: "CloudKit refused the request because the account is managed and restricted.",
        why: "The system restricts CloudKit for this account. Apple calls it nonrecoverable.",
        next: "Don't retry. Tell the user sync isn't available for this account.",
        ..entry(32, "managedAccountRestricted")
    },
    CloudKitError {
        means: "The user isn't a participant of the share yet.",
        why: "The share invited an email address or phone number that isn't linked to the user's iCloud account.",
        next: "Open the share URL so the user can verify the address or number they were invited with.",
        ..entry(33, "participantMayNeedVerification")
    },
    CloudKitError {
        means: "The connection dropped before CloudKit's response arrived.",
        why: "The request may or may not have gone through.",
        next: "Retry if running the operation twice is harmless. Otherwise check the server first to see whether it went through.",
        ..entry(34, "serverResponseLost")
    },
    CloudKitError {
        means: "The system can't access an asset.",
        why: "Apple gives no cause beyond the asset being unavailable.",
        next: "Apple gives no steps for this code. Log the error's userInfo, which may say more.",
        ..entry(35, "assetNotAvailable")
    },
    CloudKitError {
        means: "The user's iCloud account is signed in but not ready for CloudKit yet.",
        why: "The account is available but still getting ready, and its status reads temporarilyUnavailable.",
        next: "Don't delete cached data and don't queue more operations. Listen for the account-changed notification, and retry once the status is available.",
        engine_retries: true,
        ..entry(36, "accountTemporarilyUnavailable")
    },
    CloudKitError {
        means: "The user is already invited to this share.",
        why: "They have an invitation they haven't accepted yet.",
        next: "Have the user accept the existing invitation before continuing.",
        ..entry(37, "participantAlreadyInvited")
    },
];
