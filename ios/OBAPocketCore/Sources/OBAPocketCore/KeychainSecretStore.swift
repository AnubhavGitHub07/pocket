import Foundation
import Security

/// Keeps the core's secrets (feed API keys) in the Keychain instead of
/// `state.json`. Give the app and its widget the same `accessGroup` (their
/// App Group) so both can read them; `nil` keeps them to this app.
///
/// Readable after the phone's first unlock since a restart, as the widget
/// needs, and never copied to another phone: setting up again after a
/// restore asks for the key again.
public final class KeychainSecretStore: SecretStore {
    private let service: String
    private let accessGroup: String?

    public init(service: String = "org.onebusaway.pocket.feed", accessGroup: String?) {
        self.service = service
        self.accessGroup = accessGroup
    }

    private func query(_ key: String) -> [CFString: Any] {
        var query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: key,
            kSecUseDataProtectionKeychain: true,
        ]
        if let accessGroup { query[kSecAttrAccessGroup] = accessGroup }
        return query
    }

    public func get(key: String) throws -> String? {
        var query = query(key)
        query[kSecReturnData] = true
        query[kSecMatchLimit] = kSecMatchLimitOne
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecItemNotFound { return nil }
        try check(status)
        guard let data = item as? Data, let value = String(data: data, encoding: .utf8) else {
            throw SecretError.Unavailable(detail: "the saved value isn't text")
        }
        return value
    }

    public func set(key: String, value: String) throws {
        let data = Data(value.utf8)
        let status = SecItemUpdate(
            query(key) as CFDictionary, [kSecValueData: data] as CFDictionary
        )
        guard status == errSecItemNotFound else { return try check(status) }
        var item = query(key)
        item[kSecValueData] = data
        item[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        try check(SecItemAdd(item as CFDictionary, nil))
    }

    public func remove(key: String) throws {
        let status = SecItemDelete(query(key) as CFDictionary)
        if status != errSecItemNotFound { try check(status) }
    }

    private func check(_ status: OSStatus) throws {
        guard status != errSecSuccess else { return }
        let message = SecCopyErrorMessageString(status, nil) as String? ?? "error \(status)"
        throw SecretError.Unavailable(detail: message)
    }
}
