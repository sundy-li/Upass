// A disposable peer inside a fixture bundle. No live app, vault access or biometric prompt.
import Foundation
@main struct Probe {
    static func main() {
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { exit(2) }; defer { close(fd) }
        let path = Array((ProcessInfo.processInfo.environment["HOME"]! + "/.upass-ssh/cli.sock").utf8CString)
        var address = sockaddr_un(); address.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &address.sun_path) { dest in
            precondition(path.count <= dest.count)
            path.withUnsafeBytes { dest.copyBytes(from: $0) }
        }
        let size = socklen_t(MemoryLayout<sockaddr_un>.size)
        let status = withUnsafePointer(to: &address) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(fd, $0, size) } }
        guard status == 0 else { exit(2) }
        // Exercise the same dynamic signature check as the actual desktop handler.
        guard verifyCLI(fd) else { exit(1) }
        if CommandLine.arguments.dropFirst().first == "proxy-fixture" {
            // Exercise the shipped CLI's proxy protocol without platform UI or any real key.
            let io = FileHandle(fileDescriptor: fd)
            func bytes(_ count: Int) -> Data { var out = Data(); while out.count < count { let part = io.readData(ofLength: count-out.count); if part.isEmpty {exit(2)}; out.append(part) }; return out }
            let n = bytes(4).reduce(0) { ($0 << 8) | Int($1) }; guard n > 0, n < 4096 else {exit(2)}
            guard let obj = (try? JSONSerialization.jsonObject(with: bytes(n))) as? [String:Any], obj["project"] as? String != nil,
                  let grant = obj["grant"] as? [Any], grant.count == 4, grant[1] as? String == "/bin/sh", grant[2] as? [String:String] == ["OPENAI_API_KEY":"upass://123/password"] else {exit(2)}
            let data = try! JSONSerialization.data(withJSONObject: [12345, String(repeating:"a",count:64)] as [Any]); var len = UInt32(data.count).bigEndian
            withUnsafeBytes(of:&len){io.write(Data($0))}; io.write(data)
        }
        exit(0)
    }
}
