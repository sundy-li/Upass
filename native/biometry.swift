import CryptoKit
import Foundation
import LocalAuthentication
#if os(macOS)
import AppKit
import LocalAuthenticationEmbeddedUI
#endif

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
    let context = LAContext()
    context.localizedReason = "解锁 Upass 保管库"
    context.localizedFallbackTitle = ""
    defer { context.invalidate() }
    return unseal(input, count, out, context)
}
private func unseal(_ input: UnsafePointer<UInt8>, _ count: Int, _ out: UnsafeMutablePointer<UInt8>, _ context: LAContext) -> Bool {
    do {
        let blob = try JSONDecoder().decode(Envelope.self, from: Data(bytes: input, count: count))
        let enclave = try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: blob.enclave, authenticationContext: context)
        let secret = try enclave.sharedSecretFromKeyAgreement(with: P256.KeyAgreement.PublicKey(x963Representation: blob.peer))
        var key = try AES.GCM.open(AES.GCM.SealedBox(combined: blob.box), using: wrappingKey(secret))
        defer { key.resetBytes(in: 0..<key.count) }
        guard key.count == 32 else { return false }
        key.copyBytes(to: out, count: 32)
        return true
    } catch { return false }
}

#if os(macOS)
// Verify the live peer using the kernel audit token (including PID generation), not argv or PID alone.
@_cdecl("up_cli_verify_peer") public func verifyCLI(_ fd: Int32) -> Bool {
    var peer = audit_token_t()
    var len = socklen_t(MemoryLayout.size(ofValue: peer))
    guard getsockopt(fd, 0, LOCAL_PEERTOKEN, &peer, &len) == 0, len == MemoryLayout.size(ofValue: peer),
          let hash = Bundle.main.object(forInfoDictionaryKey: "UpassCLIHash") as? String,
          hash.utf8.count == 40, hash.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }) else { return false }
    let attrs = [kSecGuestAttributeAudit as String: Data(bytes: &peer, count: Int(len))] as CFDictionary
    var guest: SecCode?, rule: SecRequirement?
    let flags = SecCSFlags(rawValue: 0)
    guard SecCodeCopyGuestWithAttributes(nil, attrs, flags, &guest) == errSecSuccess, let guest,
          SecRequirementCreateWithString("cdhash H\"\(hash)\"" as CFString, flags, &rule) == errSecSuccess, let rule else { return false }
    return SecCodeCheckValidity(guest, flags, rule) == errSecSuccess
}
// Fresh context for each explicit CLI approval. Never authorize vault unlock this way.
@_cdecl("up_cli_approve") public func approveCLI(_ message: UnsafePointer<CChar>) -> Bool {
    guard !Thread.isMainThread else { return false }
    let context = LAContext()
    defer { context.invalidate() }
    let done = DispatchSemaphore(value: 0)
    var allowed = false
    context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: String(cString: message)) { ok, _ in
        allowed = ok; done.signal()
    }
    return done.wait(timeout: .now() + 55) == .success && allowed
}
// NSH calls from its engine thread, key agreement from a worker. AppKit and
// the ticket registry are main-queue confined. Never replace the first responder.
private var nextTicket: UInt64 = 0
private var gate: (id: UInt64, view: LAAuthenticationView, observers: [NSObjectProtocol])?
private func dismiss(_ id: UInt64) {
    guard let current = gate, current.id == id else { return }
    gate = nil
    for o in current.observers { NotificationCenter.default.removeObserver(o) }
    current.view.context.invalidate()
    current.view.removeFromSuperview()
}
private func onMain<T>(_ f: () -> T) -> T {
    if Thread.isMainThread { return f() }
    return DispatchQueue.main.sync(execute: f)
}
@_cdecl("up_gate_bio_start") public func gateStart(_ reason: UnsafePointer<CChar>) -> UInt64 {
    let purpose = String(cString: reason)
    return onMain {
        guard NSApp.isActive, let w = NSApp.keyWindow, w.title == "Upass", let host = w.contentView, w.isVisible, !w.isMiniaturized else { return 0 }
        if let current = gate { dismiss(current.id) }
        let context = LAContext()
        context.localizedReason = purpose
        context.localizedFallbackTitle = ""
        let icon = LAAuthenticationView(context: context, controlSize: .regular)
        icon.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(icon, positioned: .above, relativeTo: nil)
        NSLayoutConstraint.activate([icon.topAnchor.constraint(equalTo: host.topAnchor, constant: 18), icon.trailingAnchor.constraint(equalTo: host.trailingAnchor, constant: -20)])
        nextTicket += 1
        let id = nextTicket
        let observers = [NSWindow.didResignKeyNotification, NSWindow.willCloseNotification].map { name in
            NotificationCenter.default.addObserver(forName: name, object: w, queue: .main) { _ in dismiss(id) }
        }
        gate = (id, icon, observers)
        return id
    }
}
@_cdecl("up_gate_bio_valid") public func gateValid(_ id: UInt64) -> Bool { onMain { gate?.id == id && NSApp.isActive && gate?.view.window?.isKeyWindow == true } }
@_cdecl("up_gate_bio_end") public func gateEnd(_ id: UInt64) { onMain { dismiss(id) } }
@_cdecl("up_gate_bio_unwrap") public func gateUnwrap(_ id: UInt64, _ input: UnsafePointer<UInt8>, _ count: Int, _ out: UnsafeMutablePointer<UInt8>) -> Bool {
    guard !Thread.isMainThread, let context: LAContext = onMain({ gate?.id == id ? gate?.view.context : nil }) else { return false }
    // Pair the visible icon with an explicit biometric policy evaluation. Only
    // key agreement with the same authorized context can yield the vault key.
    let done = DispatchSemaphore(value: 0)
    var authenticated = false
    context.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: context.localizedReason) { ok, _ in authenticated = ok; done.signal() }
    done.wait()
    guard authenticated else { return false }
    context.interactionNotAllowed = true // Never fall back to a modal prompt.
    return unseal(input, count, out, context)
}
#endif
