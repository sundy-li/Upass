import CryptoKit
import Foundation
import LocalAuthentication

// No keychain access group or exportable private key is needed (including in
// the ad-hoc Mac build). The SEP representation can only be used by this SEP.
private struct Envelope: Codable { let enclave, peer, box: Data }
private let domain = Data("app.upass.biometry.v1".utf8)
private func wrappingKey(_ secret: SharedSecret) -> SymmetricKey {
    secret.hkdfDerivedSymmetricKey(using: SHA256.self, salt: domain, sharedInfo: Data(), outputByteCount: 32)
}
@_cdecl("up_bio_available") public func available() -> Bool {
    SecureEnclave.isAvailable && LAContext().canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil)
}
@_cdecl("up_bio_wrap") public func wrap(_ input: UnsafePointer<UInt8>, _ out: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
    guard available(), let acl = SecAccessControlCreateWithFlags(nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, [.privateKeyUsage, .biometryCurrentSet], nil) else { return 0 }
    do {
        let enclave = try SecureEnclave.P256.KeyAgreement.PrivateKey(accessControl: acl)
        let peer = P256.KeyAgreement.PrivateKey()
        let secret = try peer.sharedSecretFromKeyAgreement(with: enclave.publicKey)
        let box = try AES.GCM.seal(Data(bytes: input, count: 32), using: wrappingKey(secret))
        guard let combined = box.combined else { return 0 }
        let blob = try JSONEncoder().encode(Envelope(enclave: enclave.dataRepresentation, peer: peer.publicKey.x963Representation, box: combined))
        guard blob.count <= capacity else { return 0 }
        blob.copyBytes(to: out, count: blob.count)
        return blob.count
    } catch { return 0 }
}
@_cdecl("up_bio_unwrap") public func unwrap(_ input: UnsafePointer<UInt8>, _ count: Int, _ out: UnsafeMutablePointer<UInt8>) -> Bool {
    do {
        let blob = try JSONDecoder().decode(Envelope.self, from: Data(bytes: input, count: count))
        let context = LAContext()
        context.localizedReason = "解锁 Upass 保管库"
        context.localizedFallbackTitle = ""
        defer { context.invalidate() }
        let enclave = try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: blob.enclave, authenticationContext: context)
        let secret = try enclave.sharedSecretFromKeyAgreement(with: P256.KeyAgreement.PublicKey(x963Representation: blob.peer))
        var key = try AES.GCM.open(AES.GCM.SealedBox(combined: blob.box), using: wrappingKey(secret))
        defer { key.resetBytes(in: 0..<key.count) }
        guard key.count == 32 else { return false }
        key.copyBytes(to: out, count: 32)
        return true
    } catch { return false }
}
