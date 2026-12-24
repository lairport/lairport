import SwiftUI

struct GreetingScreen: View {
  let name: String
  let close: () -> Void

  var body: some View {
    VStack(spacing: 16) {
      Text("Hello, \(name)!").font(.title)
      Button("Done", action: close)
    }
  }
}
