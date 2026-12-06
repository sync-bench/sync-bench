import CloudKit

/// A record as the simulated server holds it: one opaque value per field. CloudKit's field names
/// start with a letter, so the keys this package adds start with `~` and can't meet an app's.
///
/// A value is archived with `NSKeyedArchiver`; an asset is its file's bytes, so it counts toward a
/// storage limit as an upload would.
enum RecordFields {
  private static let typeKey = "~type"
  private static let encryptedPrefix = "~encrypted~"
  private static let assetPrefix = "~asset~"
  private static let valueClasses: [AnyClass] = [
    NSString.self, NSNumber.self, NSDate.self, NSData.self, NSArray.self,
    CKRecord.Reference.self,
  ]

  static func encode(_ record: CKRecord) throws -> [String: Data] {
    var fields = [typeKey: Data(record.recordType.utf8)]

    for key in record.allKeys() {
      guard let value = record.object(forKey: key) else { continue }

      if let asset = value as? CKAsset {
        fields[assetPrefix + key] = try assetBytes(asset, record: record, key: key)
      } else {
        fields[key] = try archive(value, record: record, key: key)
      }
    }

    for key in record.encryptedValues.allKeys() {
      guard let value = record.encryptedValues[key] else { continue }

      fields[encryptedPrefix + key] = try archive(value, record: record, key: key)
    }

    return fields
  }

  static func recordType(of fields: [String: Data]) -> CKRecord.RecordType? {
    fields[typeKey].map { String(decoding: $0, as: UTF8.self) }
  }

  /// The server's change tag of the copy a record was made from, or nil for a record the app made
  /// fresh, which iCloud refuses over one it already holds.
  static func tag(of record: CKRecord) -> UInt64? {
    record.recordChangeTag.flatMap(UInt64.init)
  }

  /// The record as the server holds it, carrying `tag` in its system fields as a fetched record
  /// carries iCloud's, so an app that keeps them with `encodeSystemFields(with:)` keeps the tag.
  static func decode(_ fields: [String: Data], id: CKRecord.ID, tag: UInt64) throws -> CKRecord {
    guard let type = recordType(of: fields) else {
      throw FieldNotReadable(record: id.recordName, field: typeKey)
    }

    let record = try tagged(CKRecord(recordType: type, recordID: id), tag: tag)
    for (key, bytes) in fields where key != typeKey {
      if key.hasPrefix(assetPrefix) {
        let field = String(key.dropFirst(assetPrefix.count))
        record[field] = try asset(bytes, record: id, field: field)
      } else if key.hasPrefix(encryptedPrefix) {
        let field = String(key.dropFirst(encryptedPrefix.count))
        record.encryptedValues[field] = try unarchive(bytes, record: id, field: field)
      } else {
        record.setObject(try unarchive(bytes, record: id, field: key), forKey: key)
      }
    }

    return record
  }

  /// `recordChangeTag` has no setter, so the tag goes in through the archive `CKRecord(coder:)`
  /// reads, under the key `encodeSystemFields(with:)` writes it to. The engine's tests fail if
  /// CloudKit renames it.
  private static func tagged(_ record: CKRecord, tag: UInt64) throws -> CKRecord {
    let archiver = NSKeyedArchiver(requiringSecureCoding: true)
    record.encodeSystemFields(with: archiver)
    archiver.encode(String(tag), forKey: "ETag")
    archiver.finishEncoding()

    let unarchiver: NSKeyedUnarchiver
    do {
      unarchiver = try NSKeyedUnarchiver(forReadingFrom: archiver.encodedData)
    } catch {
      throw FieldNotReadable(record: record.recordID.recordName, field: "ETag", cause: error)
    }
    defer { unarchiver.finishDecoding() }

    guard let tagged = CKRecord(coder: unarchiver) else {
      throw FieldNotReadable(record: record.recordID.recordName, field: "ETag")
    }

    return tagged
  }

  private static func archive(_ value: Any, record: CKRecord, key: String) throws -> Data {
    do {
      return try NSKeyedArchiver.archivedData(withRootObject: value, requiringSecureCoding: true)
    } catch {
      throw FieldNotReadable(record: record.recordID.recordName, field: key, cause: error)
    }
  }

  private static func unarchive(_ bytes: Data, record: CKRecord.ID, field: String) throws
    -> __CKRecordObjCValue
  {
    let value: Any?
    do {
      value = try NSKeyedUnarchiver.unarchivedObject(ofClasses: valueClasses, from: bytes)
    } catch {
      throw FieldNotReadable(record: record.recordName, field: field, cause: error)
    }

    guard let value = value as? __CKRecordObjCValue else {
      throw FieldNotReadable(record: record.recordName, field: field)
    }

    return value
  }

  private static func assetBytes(_ asset: CKAsset, record: CKRecord, key: String) throws -> Data {
    guard let url = asset.fileURL else {
      throw FieldNotReadable(record: record.recordID.recordName, field: key)
    }

    do {
      return try Data(contentsOf: url)
    } catch {
      throw FieldNotReadable(record: record.recordID.recordName, field: key, cause: error)
    }
  }

  /// Written to a file of its own, as a fetched asset is a file CloudKit downloaded.
  private static func asset(_ bytes: Data, record: CKRecord.ID, field: String) throws -> CKAsset {
    let file = FileManager.default.temporaryDirectory
      .appending(path: "SyncBenchLab-\(UUID().uuidString)")
    do {
      try bytes.write(to: file)
    } catch {
      throw FieldNotReadable(record: record.recordName, field: field, cause: error)
    }

    return CKAsset(fileURL: file)
  }
}

/// A field the simulated engine couldn't carry: a value of a type CloudKit doesn't store, an
/// asset whose file is gone, or bytes that don't read back.
public struct FieldNotReadable: LocalizedError {
  public let record: String
  public let field: String
  public var cause: (any Error)?

  public var errorDescription: String? {
    let because = cause.map { ": \($0.localizedDescription)" } ?? ""
    return "The simulated iCloud couldn't carry field \(field) of record \(record)\(because)."
  }
}
