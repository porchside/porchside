import Foundation
import Security

/// Keeps the sign-in where only this app on this device can read it.
enum Vault {
    private static let item: [CFString: Any] = [
        kSecClass: kSecClassGenericPassword,
        kSecAttrService: "io.github.porchside",
        kSecAttrAccount: "session",
    ]

    static func read() -> String? {
        var query = item
        query[kSecReturnData] = true
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }

    static func write(_ session: String?) {
        SecItemDelete(item as CFDictionary)
        guard let session else { return }
        var query = item
        query[kSecValueData] = Data(session.utf8)
        query[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(query as CFDictionary, nil)
    }
}
