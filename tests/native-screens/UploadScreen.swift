import SwiftUI

/// A screen that only the check has. It sends a file of 2 MB, and one that is too large.
struct UploadScreen: View {
    let props: StatusProps
    @ObservedObject var navigator: NativeNavigator

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            ForEach([2, 11], id: \.self) { megabytes in
                Button("Send \(megabytes) MB") { send(megabytes) }
            }
            if let status = props.status { Text(status) }
        }
        .padding(16)
    }

    // tests/visual/plans.mjs makes the same bytes, to compare their hash with the server's.
    private func send(_ megabytes: Int) {
        let bytes = Data((0..<megabytes * 1024 * 1024).map { UInt8($0 % 251) })
        navigator.post(
            "/upload", ["_method": "patch", "title": "Upload"],
            files: ["file": NativeFile(name: "check.bin", type: "application/octet-stream", data: bytes)])
    }
}
