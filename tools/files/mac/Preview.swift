import AppKit
import MetalKit
import Quartz

extension NSColor {
  static let paper = NSColor(name: nil) { look in
    let dark = look.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
    return dark
      ? NSColor(srgbRed: 48 / 255, green: 49 / 255, blue: 52 / 255, alpha: 1)
      : NSColor(srgbRed: 247 / 255, green: 246 / 255, blue: 243 / 255, alpha: 1)
  }
}

private final class Canvas: NSView {
  override func draw(_ dirtyRect: NSRect) {
    NSColor.paper.setFill()
    dirtyRect.fill()
  }
}

private final class Rail: NSView {
  override func draw(_ dirtyRect: NSRect) {
    NSColor.labelColor.withAlphaComponent(0.065).setFill()
    NSBezierPath(roundedRect: bounds, xRadius: bounds.height / 2, yRadius: bounds.height / 2).fill()
  }
}

// Keep standard button tracking, keyboard focus and accessibility.
final class ModeButton: NSButton {
  override var alignmentRectInsets: NSEdgeInsets { .init() }
  private var over = false
  private var tracking: NSTrackingArea?
  override func updateTrackingAreas() {
    super.updateTrackingAreas()
    if let tracking { removeTrackingArea(tracking) }
    let area = NSTrackingArea(
      rect: .zero, options: [.activeAlways, .inVisibleRect, .mouseEnteredAndExited], owner: self)
    addTrackingArea(area)
    tracking = area
  }
  override func mouseEntered(with event: NSEvent) {
    over = true
    needsDisplay = true
  }
  override func mouseExited(with event: NSEvent) {
    over = false
    needsDisplay = true
  }
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func draw(_ dirtyRect: NSRect) {
    let selected = state == .on
    let bg =
      selected
      ? NSColor.labelColor : NSColor.labelColor.withAlphaComponent(over && isEnabled ? 0.08 : 0)
    (isHighlighted ? bg.blended(withFraction: 0.18, of: .systemGray) ?? bg : bg).setFill()
    NSBezierPath(roundedRect: bounds, xRadius: bounds.height / 2, yRadius: bounds.height / 2).fill()
    let ink =
      selected ? NSColor.paper : NSColor.labelColor.withAlphaComponent(isEnabled ? 0.82 : 0.38)
    let attributes: [NSAttributedString.Key: Any] = [
      .font: NSFont.systemFont(ofSize: 12, weight: .semibold), .foregroundColor: ink,
    ]
    let label = bounds.width >= 76 ? title : ""
    let size = label.size(withAttributes: attributes)
    let width: CGFloat = 16
    let x = (bounds.width - size.width - width - (label.isEmpty ? 0 : 5)) / 2
    if let symbol = image?.withSymbolConfiguration(.init(paletteColors: [ink])) {
      let scale = min(width / symbol.size.width, width / symbol.size.height)
      let w = symbol.size.width * scale
      let h = symbol.size.height * scale
      symbol.draw(in: NSRect(x: x + (width - w) / 2, y: bounds.midY - h / 2, width: w, height: h))
    }
    label.draw(
      at: NSPoint(x: x + width + 5, y: bounds.midY - size.height / 2), withAttributes: attributes)
  }
}

@objc(ScriptPreview)
final class ScriptPreview: NSViewController, QLPreviewingController {
  private var request: Render?
  private let image = NSImageView()
  private let model = Orbit(frame: .zero, device: MTLCreateSystemDefaultDevice())
  private var canRotate = false
  private let hint = NSTextField(labelWithString: "")
  private let code = NSTextView.scrollableTextView()
  private let titleLabel = NSTextField(labelWithString: "")
  private let subtitle = NSTextField(labelWithString: "")
  private let rail = Rail()
  private var tabs = [ModeButton]()
  private var controlWidth: NSLayoutConstraint!

  override func loadView() {
    // Only Quick Look needs a preferred size. SwiftUI already sizes the
    // standalone view to the space below the window title bar.
    if Bundle.main.bundleURL.pathExtension == "appex" {
      preferredContentSize = NSSize(width: 800, height: 600)
    }
    view = Canvas(frame: NSRect(origin: .zero, size: preferredContentSize))
    view.wantsLayer = true
    titleLabel.font = .systemFont(ofSize: 18, weight: .semibold)
    subtitle.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
    subtitle.textColor = .secondaryLabelColor
    for label in [titleLabel, subtitle] {
      label.lineBreakMode = .byTruncatingTail
      label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    }
    let labels = NSStackView(views: [titleLabel, subtitle])
    labels.orientation = .vertical
    labels.alignment = .leading
    labels.spacing = 3
    let bar = NSStackView()
    if let url = Bundle(for: ScriptPreview.self).url(forResource: "Script", withExtension: "icns"),
      let mark = NSImage(contentsOf: url)
    {
      let logo = NSImageView(image: mark)
      logo.imageScaling = .scaleProportionallyUpOrDown
      logo.widthAnchor.constraint(equalToConstant: 44).isActive = true
      logo.heightAnchor.constraint(equalToConstant: 44).isActive = true
      logo.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
      logo.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
      bar.addArrangedSubview(logo)
    }
    bar.addArrangedSubview(labels)
    bar.addArrangedSubview(rail)
    bar.distribution = .fill
    bar.spacing = 10
    rail.heightAnchor.constraint(equalToConstant: 38).isActive = true
    controlWidth = rail.widthAnchor.constraint(equalToConstant: 192)
    controlWidth.isActive = true
    for (i, pair) in [("Model", "cube"), ("Source", "chevron.left.forwardslash.chevron.right")]
      .enumerated()
    {
      let button = ModeButton(title: pair.0, target: self, action: #selector(choose(_:)))
      button.isBordered = false
      button.image = NSImage(systemSymbolName: pair.1, accessibilityDescription: nil)
      button.tag = i
      button.toolTip = pair.0
      button.setAccessibilityLabel(pair.0)
      button.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
      button.translatesAutoresizingMaskIntoConstraints = false
      rail.addSubview(button)
      tabs.append(button)
      NSLayoutConstraint.activate([
        button.widthAnchor.constraint(equalTo: rail.widthAnchor, multiplier: 0.5, constant: -3),
        button.heightAnchor.constraint(equalToConstant: 32),
        button.centerYAnchor.constraint(equalTo: rail.centerYAnchor),
      ])
      if i == 0 {
        button.leadingAnchor.constraint(equalTo: rail.leadingAnchor, constant: 3).isActive = true
      } else {
        button.trailingAnchor.constraint(equalTo: rail.trailingAnchor, constant: -3).isActive = true
      }
    }
    hint.toolTip = "Pan with Shift-drag or the middle mouse button. Double-click to reset."
    hint.font = .systemFont(ofSize: 11, weight: .medium)
    hint.textColor = .secondaryLabelColor
    hint.lineBreakMode = .byTruncatingTail
    hint.alignment = .center
    hint.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    model.isPaused = true
    image.imageScaling = .scaleProportionallyUpOrDown
    image.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    image.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
    for v in [bar, image, model, code, hint] {
      v.translatesAutoresizingMaskIntoConstraints = false
      view.addSubview(v)
    }
    NSLayoutConstraint.activate([
      bar.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      bar.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
      bar.topAnchor.constraint(equalTo: view.topAnchor),
      bar.heightAnchor.constraint(equalToConstant: 72),
      hint.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -12),
      hint.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      hint.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
    ])
    for v in [image, model, code] {
      NSLayoutConstraint.activate([
        v.topAnchor.constraint(equalTo: bar.bottomAnchor),
        v.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: v === model ? -28 : 0),
        v.leadingAnchor.constraint(equalTo: view.leadingAnchor),
        v.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      ])
    }
    let text = code.documentView as! NSTextView
    text.isEditable = false
    text.isAutomaticQuoteSubstitutionEnabled = false
    text.isAutomaticLinkDetectionEnabled = false
    text.textContainerInset = NSSize(width: 19, height: 16)
    code.hasVerticalScroller = true
    showSource(false)
  }

  override func viewWillLayout() {
    super.viewWillLayout()
    let compact = view.bounds.width < 490
    controlWidth.constant = compact ? 88 : 192
    let gestures =
      compact
      ? "Drag to orbit  ·  ⇧ drag to pan  ·  Scroll to zoom  ·  2× reset"
      : "Drag to orbit    ·    Shift-drag to pan    ·    Scroll to zoom    ·    Double-click to reset"
    if hint.stringValue != gestures { hint.stringValue = gestures }
    if let full = subtitle.toolTip {
      let concise = full.replacingOccurrences(of: "   ·   ", with: " · ").replacingOccurrences(
        of: " × ", with: "×")
      let display = compact ? concise : full
      if subtitle.stringValue != display { subtitle.stringValue = display }
    }
  }

  override func viewDidDisappear() {
    super.viewDidDisappear()
    request?.stop()
  }

  @objc private func choose(_ sender: ModeButton) { showSource(sender.tag == 1) }

  private func showSource(_ show: Bool) {
    code.isHidden = !show
    image.isHidden = show || canRotate
    model.isHidden = show || !canRotate
    hint.isHidden = model.isHidden
    if !model.isHidden { model.needsDisplay = true }
    for button in tabs {
      button.state = button.tag == (show ? 1 : 0) ? .on : .off
      button.setAccessibilityValue(button.state == .on ? "Selected" : "")
      button.needsDisplay = true
    }
  }

  func preparePreviewOfFile(at url: URL) async throws {
    _ = view
    request?.stop()
    let job = Render()
    request = job
    image.image = nil
    canRotate = model.show(nil)
    titleLabel.stringValue = url.deletingPathExtension().lastPathComponent
    subtitle.toolTip = nil
    subtitle.stringValue = "Reading script…"
    tabs.forEach { $0.isEnabled = false }
    showSource(false)
    let (source, frame, reason) = try await withTaskCancellationHandler {
      try await Task.detached(priority: .userInitiated) {
        try job.load(url, width: 1200, height: 800, interactive: true)
      }.value
    } onCancel: {
      job.stop()
    }
    guard request === job, !Task.isCancelled else { throw CancellationError() }
    let text = code.documentView as! NSTextView
    text.textStorage?.setAttributedString(Self.highlight(source))
    text.scrollToBeginningOfDocument(nil)
    if let frame {
      image.image = NSImage(cgImage: frame.image, size: .zero)
      canRotate = model.show(frame.mesh)
      titleLabel.stringValue = frame.name
      subtitle.toolTip = frame.details
      subtitle.stringValue = frame.details
    } else {
      subtitle.stringValue = reason ?? "Model unavailable · showing source"
      subtitle.toolTip = subtitle.stringValue
    }
    tabs[0].isEnabled = frame != nil
    tabs[1].isEnabled = true
    showSource(frame == nil)
  }

  private static func highlight(_ source: String) -> NSAttributedString {
    let style = NSMutableParagraphStyle()
    style.lineSpacing = 4
    let result = NSMutableAttributedString(
      string: source,
      attributes: [
        .paragraphStyle: style, .font: NSFont.monospacedSystemFont(ofSize: 13, weight: .regular),
        .foregroundColor: NSColor.labelColor,
      ])
    let pattern =
      #"(//[^\n]*)|("(?:\\.|[^"\\])*")|(#[\da-fA-F]{6,8}\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[eE][+-]?\d+)?(?:ms|mm|um|nm|cm|deg|rad|in|m|kg/m3|kg|N\*s/m|N\*m\*s/rad|N/m|N\*m/rad|N\*m|N)?\b|(?<=\))kg\*m2\b)|((?m:^[ \t]*(?:mechanism|hinge|slide|axis|bearing|site|pose|coverage|base|moving|mass|density|center|inertia|friction|damping|grasp|test_stop|obstacle|sweep|allow_contact|loose|motor|sequence)\b)|\b(?:design|language|param|length|angle|count|part|body|color|material|solid|profile|group|let|for|in|if|else|repeat|rotate|translate|pivot|place|finish|surface|path|scale|component|instances|label|row|fit|at|members|layout|assert|override|cast|by|to|boxes|colliders|clearance|between|touch|offset|pads|approach|probe|size)\b(?!\())|(\b[a-zA-Z_]\w*(?=\()|\|>)"#
    func tint(_ light: Int, _ dark: Int) -> NSColor {
      NSColor(name: nil) { appearance in
        let c = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light
        return NSColor(
          srgbRed: CGFloat(c >> 16) / 255, green: CGFloat(c >> 8 & 255) / 255,
          blue: CGFloat(c & 255) / 255, alpha: 1)
      }
    }
    let colors: [NSColor] = [
      .secondaryLabelColor, tint(0x156957, 0xa0dabd),
      tint(0xa43709, 0xff9967), tint(0x703ba5, 0xd4adff), tint(0x125b97, 0x7ec3ff),
    ]
    let regex = try! NSRegularExpression(pattern: pattern)
    regex.enumerateMatches(
      in: source, range: NSRange(location: 0, length: min(result.length, 65536))
    ) { m, _, _ in
      guard let m else { return }
      for i in colors.indices where m.range(at: i + 1).location != NSNotFound {
        result.addAttribute(.foregroundColor, value: colors[i], range: m.range)
      }
    }
    return result
  }
}
