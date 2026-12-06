import CloudKit

/// The adapter an app adopts in place of `CKSyncEngine`, so its sync code runs unchanged against
/// Apple's engine in the app and against the simulated iCloud in a test. It mirrors
/// `CKSyncEngine`'s surface: the pending changes in its state, `fetchChanges` and `sendChanges`,
/// and a delegate that handles events and hands over the next batch to send.
///
/// Records, IDs, zones, pending changes and errors are CloudKit's own types. Events and batches are
/// this package's, named as `CKSyncEngine`'s are, because CloudKit's can't be made outside it.
public protocol SyncEngine: AnyObject, Sendable {
  var state: any SyncEngineState { get }
  func fetchChanges() async throws
  func sendChanges() async throws
}

public protocol SyncEngineState: AnyObject, Sendable {
  var pendingRecordZoneChanges: [CKSyncEngine.PendingRecordZoneChange] { get }
  var pendingDatabaseChanges: [CKSyncEngine.PendingDatabaseChange] { get }
  func add(pendingRecordZoneChanges: [CKSyncEngine.PendingRecordZoneChange])
  func remove(pendingRecordZoneChanges: [CKSyncEngine.PendingRecordZoneChange])
  func add(pendingDatabaseChanges: [CKSyncEngine.PendingDatabaseChange])
  func remove(pendingDatabaseChanges: [CKSyncEngine.PendingDatabaseChange])
}

/// Held weakly by its engine, as `CKSyncEngine` holds its delegate.
public protocol SyncEngineDelegate: AnyObject, Sendable {
  func handleEvent(_ event: SyncEngineEvent, syncEngine: any SyncEngine) async
  func nextRecordZoneChangeBatch(
    _ context: SendChangesContext, syncEngine: any SyncEngine
  ) async -> RecordZoneChangeBatch?
}

/// What an app keeps between launches and hands back to its engine, from the latest
/// `stateUpdate`. It's `Codable` and opaque, and it restores only the kind of engine that made it.
public struct SyncEngineStateSerialization: Codable, Sendable {
  enum Storage: Codable, Sendable {
    case cloudKit(CKSyncEngine.State.Serialization)
    case simulated(SimulatedState)
  }

  let storage: Storage

  init(storage: Storage) {
    self.storage = storage
  }

  /// For an app moving onto this package: the state its own `CKSyncEngine` saved, so the first
  /// launch on `CloudKitSyncEngine` carries on rather than refetching everything and losing what
  /// it still had to send.
  public init(cloudKit serialization: CKSyncEngine.State.Serialization) {
    storage = .cloudKit(serialization)
  }
}

public struct StateNotForThisEngine: LocalizedError {
  public var errorDescription: String? {
    "This state was saved by the other kind of sync engine, Apple's or the simulated one, so it "
      + "can't restore this one. Start this engine with no state, or with state it saved itself."
  }
}

/// `CKSyncEngine.Event`'s cases, carrying what an app reads from each.
public enum SyncEngineEvent: Sendable {
  case stateUpdate(StateUpdate)
  case accountChange(AccountChange)
  case fetchedDatabaseChanges(FetchedDatabaseChanges)
  case fetchedRecordZoneChanges(FetchedRecordZoneChanges)
  case sentDatabaseChanges(SentDatabaseChanges)
  case sentRecordZoneChanges(SentRecordZoneChanges)
  case willFetchChanges
  case willFetchRecordZoneChanges(zoneID: CKRecordZone.ID)
  case didFetchRecordZoneChanges(zoneID: CKRecordZone.ID, error: CKError?)
  case didFetchChanges
  case willSendChanges
  case didSendChanges

  public struct StateUpdate: Sendable {
    public let stateSerialization: SyncEngineStateSerialization
  }

  public struct AccountChange: Sendable {
    public enum ChangeType: Sendable, Equatable {
      case signIn
      case signOut
      case switchAccounts
    }

    public let changeType: ChangeType
  }

  public struct FetchedDatabaseChanges: Sendable {
    public struct Deletion: Sendable {
      public let zoneID: CKRecordZone.ID
      public let reason: CKDatabase.DatabaseChange.Deletion.Reason
    }

    public let modifications: [CKRecordZone.ID]
    public let deletions: [Deletion]
  }

  public struct FetchedRecordZoneChanges: Sendable {
    public struct Deletion: Sendable {
      public let recordID: CKRecord.ID
      /// Nil only on the simulated engine, for a record this device never held, since the
      /// simulated server doesn't keep a deleted record's type.
      public let recordType: CKRecord.RecordType?
    }

    public let modifications: [CKRecord]
    public let deletions: [Deletion]
  }

  public struct SentDatabaseChanges: Sendable {
    public struct FailedZoneSave: Sendable {
      public let zone: CKRecordZone
      public let error: CKError
    }

    public let savedZones: [CKRecordZone]
    public let failedZoneSaves: [FailedZoneSave]
    public let deletedZoneIDs: [CKRecordZone.ID]
    public let failedZoneDeletes: [CKRecordZone.ID: CKError]
  }

  public struct SentRecordZoneChanges: Sendable {
    public struct FailedRecordSave: Sendable {
      public let record: CKRecord
      public let error: CKError
    }

    public let savedRecords: [CKRecord]
    public let failedRecordSaves: [FailedRecordSave]
    public let deletedRecordIDs: [CKRecord.ID]
    public let failedRecordDeletes: [CKRecord.ID: CKError]
  }
}

public struct SendChangesContext: Sendable {
  public let reason: CKSyncEngine.SyncReason
  public let options: Options

  public struct Options: Sendable {
    public let scope: Scope
  }

  /// Which pending changes this send is for.
  public struct Scope: Sendable {
    let includes: @Sendable (CKSyncEngine.PendingRecordZoneChange) -> Bool

    public func contains(_ change: CKSyncEngine.PendingRecordZoneChange) -> Bool {
      includes(change)
    }
  }
}

public struct RecordZoneChangeBatch: Sendable {
  public let recordsToSave: [CKRecord]
  public let recordIDsToDelete: [CKRecord.ID]
  public let atomicByZone: Bool

  public init(
    recordsToSave: [CKRecord], recordIDsToDelete: [CKRecord.ID], atomicByZone: Bool = false
  ) {
    self.recordsToSave = recordsToSave
    self.recordIDsToDelete = recordIDsToDelete
    self.atomicByZone = atomicByZone
  }

  /// A batch of `pendingChanges`, asking `recordProvider` for each record to save. A save it has no
  /// record for is left out.
  public init(
    pendingChanges: [CKSyncEngine.PendingRecordZoneChange],
    recordProvider: (CKRecord.ID) async -> CKRecord?
  ) async {
    var saves: [CKRecord] = []
    var deletes: [CKRecord.ID] = []
    for change in pendingChanges {
      switch change {
      case .saveRecord(let id):
        if let record = await recordProvider(id) {
          saves.append(record)
        }
      case .deleteRecord(let id):
        deletes.append(id)
      @unknown default:
        break
      }
    }

    self.init(recordsToSave: saves, recordIDsToDelete: deletes)
  }
}
