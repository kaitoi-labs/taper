import SwiftUI
import UniformTypeIdentifiers

@main struct Companion: App {
  @State private var file: URL?
  @State private var picking = false
  var body: some Scene {
    WindowGroup {
      Group {
        if let file {
          Document(file: file).id(file)
        } else {
          VStack(spacing: 14) {
            Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 82, height: 82)
            Text("Select a script in Finder and press Space.").font(.title2.bold())
            Text(
              "If the model doesn’t appear, enable the Quick Look extensions in System Settings."
            )
            .foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 380)
            Button("Open a script…") { picking = true }.controlSize(.large)
          }.padding()
        }
      }.frame(minWidth: 440, maxWidth: .infinity, minHeight: 320, maxHeight: .infinity)
        .onOpenURL { file = $0 }
        .fileImporter(isPresented: $picking, allowedContentTypes: [.plainText]) {
          if case .success(let url) = $0 { file = url }
        }
    }.defaultSize(width: 800, height: 600)
      .commands {
        CommandGroup(replacing: .newItem) {
          Button("Open…") { picking = true }.keyboardShortcut("o")
        }
      }
  }
}

private struct Document: NSViewControllerRepresentable {
  let file: URL
  func makeNSViewController(context: Context) -> ScriptPreview {
    let controller = ScriptPreview()
    Task { @MainActor in
      do { try await controller.preparePreviewOfFile(at: file) } catch is CancellationError {} catch
      { NSApp.presentError(error) }
    }
    return controller
  }
  func updateNSViewController(_ controller: ScriptPreview, context: Context) {}
}
