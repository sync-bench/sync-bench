import CloudKit

/// What a simulated engine keeps between launches, as `CKSyncEngine.State.Serialization` holds the
/// server's change tokens and the pending changes.
struct SimulatedState: Codable, Sendable {
  /// A zone by owner and name, as `CKRecordZone.ID` names it: two accounts can each share a zone
  /// called the same with this one. The owner is `CKCurrentUserDefaultName` for the device's own.
  struct Zone: Codable, Hashable, Comparable, Sendable {
    let owner: String
    let name: String

    static func < (lhs: Zone, rhs: Zone) -> Bool {
      (lhs.owner, lhs.name) < (rhs.owner, rhs.name)
    }
  }

  struct PendingRecord: Codable, Hashable, Sendable {
    enum Kind: Codable, Sendable { case save, delete }

    let kind: Kind
    let zone: Zone
    let name: String
  }

  struct PendingZone: Codable, Hashable, Sendable {
    enum Kind: Codable, Sendable { case save, delete }

    let kind: Kind
    let zone: Zone
  }

  struct KnownRecord: Codable, Sendable {
    let type: CKRecord.RecordType
  }

  var pendingRecords: [PendingRecord] = []
  var pendingZones: [PendingZone] = []
  /// The zones this device holds, which a fetch of their deletion is reported for.
  var zones: Set<Zone> = []
  var cursors: [Zone: UInt64] = [:]
  /// By zone, then record name.
  var records: [Zone: [String: KnownRecord]] = [:]
}

extension SimulatedState.Zone {
  init(_ id: CKRecordZone.ID) {
    self.init(owner: id.ownerName, name: id.zoneName)
  }

  var id: CKRecordZone.ID {
    CKRecordZone.ID(zoneName: name, ownerName: owner)
  }
}

extension SimulatedState.PendingRecord {
  init?(_ change: CKSyncEngine.PendingRecordZoneChange) {
    switch change {
    case .saveRecord(let id): self.init(kind: .save, id: id)
    case .deleteRecord(let id): self.init(kind: .delete, id: id)
    @unknown default: return nil
    }
  }

  init(kind: Kind, id: CKRecord.ID) {
    self.init(kind: kind, zone: .init(id.zoneID), name: id.recordName)
  }

  var id: CKRecord.ID {
    CKRecord.ID(recordName: name, zoneID: zone.id)
  }

  var change: CKSyncEngine.PendingRecordZoneChange {
    switch kind {
    case .save: .saveRecord(id)
    case .delete: .deleteRecord(id)
    }
  }
}

extension SimulatedState.PendingZone {
  init?(_ change: CKSyncEngine.PendingDatabaseChange) {
    switch change {
    case .saveZone(let zone): self.init(kind: .save, zone: .init(zone.zoneID))
    case .deleteZone(let id): self.init(kind: .delete, zone: .init(id))
    @unknown default: return nil
    }
  }

  var change: CKSyncEngine.PendingDatabaseChange {
    switch kind {
    case .save: .saveZone(CKRecordZone(zoneID: zone.id))
    case .delete: .deleteZone(zone.id)
    }
  }
}

/// A simulated engine's state, read and changed from any thread.
final class SimulatedEngineState: SyncEngineState, @unchecked Sendable {
  /// Guards `value`.
  private let lock = NSLock()
  private var value: SimulatedState

  init(_ value: SimulatedState) {
    self.value = value
  }

  var serialization: SyncEngineStateSerialization {
    lock.withLock { SyncEngineStateSerialization(storage: .simulated(value)) }
  }

  func update<T>(_ change: (inout SimulatedState) throws -> T) rethrows -> T {
    try lock.withLock { try change(&value) }
  }

  var pendingRecordZoneChanges: [CKSyncEngine.PendingRecordZoneChange] {
    lock.withLock { value.pendingRecords.map(\.change) }
  }

  var pendingDatabaseChanges: [CKSyncEngine.PendingDatabaseChange] {
    lock.withLock { value.pendingZones.map(\.change) }
  }

  func add(pendingRecordZoneChanges changes: [CKSyncEngine.PendingRecordZoneChange]) {
    let added = changes.compactMap(SimulatedState.PendingRecord.init)
    update { state in
      for change in added where !state.pendingRecords.contains(change) {
        state.pendingRecords.append(change)
      }
    }
  }

  func remove(pendingRecordZoneChanges changes: [CKSyncEngine.PendingRecordZoneChange]) {
    let removed = Set(changes.compactMap(SimulatedState.PendingRecord.init))
    update { $0.pendingRecords.removeAll(where: removed.contains) }
  }

  func add(pendingDatabaseChanges changes: [CKSyncEngine.PendingDatabaseChange]) {
    let added = changes.compactMap(SimulatedState.PendingZone.init)
    update { state in
      for change in added where !state.pendingZones.contains(change) {
        state.pendingZones.append(change)
      }
    }
  }

  func remove(pendingDatabaseChanges changes: [CKSyncEngine.PendingDatabaseChange]) {
    let removed = Set(changes.compactMap(SimulatedState.PendingZone.init))
    update { $0.pendingZones.removeAll(where: removed.contains) }
  }
}
