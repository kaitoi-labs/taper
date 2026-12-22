import AppKit

let svg = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
let mark =
  svg.components(separatedBy: "</g>")[0].replacingOccurrences(
    of: "0 0 368 116", with: "-14 -8 132 132") + "</g></svg>"
let image = NSImage(data: Data(mark.utf8))!
for scale in [1, 2] {
  for n in [16, 32, 128, 256, 512] {
    let w = n * scale
    let rep = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: w, bitsPerSample: 8,
      samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
      bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    image.draw(in: NSRect(x: 0, y: 0, width: w, height: w))
    NSGraphicsContext.current = nil
    let suffix = scale == 2 ? "@2x" : ""
    let url = URL(fileURLWithPath: CommandLine.arguments[2]).appendingPathComponent(
      "icon_\(n)x\(n)\(suffix).png")
    try rep.representation(using: .png, properties: [:])!.write(to: url)
  }
}
