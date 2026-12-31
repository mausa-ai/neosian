// The key that signs neosian's releases. It is made in this Mac's security chip,
// never leaves it, and signs only after its person confirmed with a finger or
// the Mac's password.
//
//   release-key create FILE         makes the key; prints its public half
//   release-key public FILE         prints the public half again
//   release-key sign FILE REASON    signs what comes in on stdin
//
// FILE holds the key as only this chip can open it: useless on another computer.
import CryptoKit
import Foundation
import LocalAuthentication
import Security

func fail(_ words: String) -> Never {
    FileHandle.standardError.write(Data("error: \(words)\n".utf8))
    exit(1)
}

func access() throws -> SecAccessControl {
    var error: Unmanaged<CFError>?
    guard let made = SecAccessControlCreateWithFlags(
        nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, [.privateKeyUsage, .userPresence], &error)
    else { throw error!.takeRetainedValue() }
    return made
}

let words = CommandLine.arguments
guard words.count >= 3, SecureEnclave.isAvailable else {
    fail("usage: release-key create|public|sign FILE [REASON], on a Mac with a security chip")
}
let file = URL(fileURLWithPath: words[2])
do {
    switch words[1] {
    case "create":
        if FileManager.default.fileExists(atPath: file.path) { fail("\(file.path) is there already") }
        let key = try SecureEnclave.P256.Signing.PrivateKey(accessControl: access())
        let made = FileManager.default.createFile(
            atPath: file.path, contents: key.dataRepresentation, attributes: [.posixPermissions: 0o600])
        if !made { fail("cannot write \(file.path)") }
        print(key.publicKey.x963Representation.base64EncodedString())
    case "public":
        let key = try SecureEnclave.P256.Signing.PrivateKey(
            dataRepresentation: Data(contentsOf: file))
        print(key.publicKey.x963Representation.base64EncodedString())
    case "sign" where words.count == 4:
        let asked = LAContext()
        asked.localizedReason = words[3]
        let key = try SecureEnclave.P256.Signing.PrivateKey(
            dataRepresentation: Data(contentsOf: file), authenticationContext: asked)
        let said = FileHandle.standardInput.readDataToEndOfFile()
        print(try key.signature(for: said).derRepresentation.base64EncodedString())
    default:
        fail("usage: release-key create|public|sign FILE [REASON]")
    }
} catch {
    fail("\(error.localizedDescription)")
}
