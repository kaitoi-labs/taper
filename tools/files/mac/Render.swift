import AppKit
import ImageIO
import QuickLookThumbnailing

struct OrbitMaps {
  let uv, pixels: Data
  let side, count: Int
}

struct OrbitMesh {
  let vertices: Data
  let indices: Data?
  let maps: OrbitMaps?
}

struct Picture {
  let name: String
  let details: String
  let image: CGImage
  let mesh: OrbitMesh?
}

// Quick Look forbids launching a helper. Render in the extension, off the UI thread.
final class Render: @unchecked Sendable {
  private let lock = NSLock()
  private var stopped = false
  private static let slots = DispatchSemaphore(value: 2)
  private static let limit = script_preview_limit()

  func stop() {
    lock.withLock {
      stopped = true
    }
  }

  func load(_ url: URL, width: Int, height: Int, interactive: Bool = false) throws -> (
    String, Picture?, String?
  ) {
    let fd = open(url.path, O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC)
    guard fd >= 0 else { throw CocoaError(.fileReadNoPermission) }
    let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
    defer { try? file.close() }
    var st = stat()
    guard fstat(fd, &st) == 0, st.st_mode & S_IFMT == S_IFREG else {
      throw CocoaError(.fileReadUnknown)
    }
    let bytes = try file.read(upToCount: Self.limit + 1) ?? Data()
    let source = String(decoding: bytes.prefix(Self.limit), as: UTF8.self)
    if bytes.count > Self.limit {
      return (source + "\n…", nil, "Over 1 MiB · source truncated")
    }
    guard st.st_size == bytes.count else {
      return (source, nil, "Incomplete read · reopen the file")
    }
    guard Self.slots.wait(timeout: .now() + 1) == .success else {
      return (source, nil, "Preview busy · try again")
    }
    defer { Self.slots.signal() }
    let (picture, reason) = draw(bytes, width, height, interactive)
    return (source, picture, reason)
  }

  private struct Target {
    let job: Render
    let width, height: Int
    var picture: Picture?
    var reason: String?
    var mesh: OrbitMesh?
    var maps: OrbitMaps?
  }

  private func draw(_ bytes: Data, _ w: Int, _ h: Int, _ interactive: Bool) -> (Picture?, String?) {
    let receive:
      @convention(c) (
        UnsafeMutableRawPointer?, UnsafePointer<DisplayVertex>?, Int, UnsafePointer<UInt32>?, Int
      ) -> Void = { ptr, vertices, count, indices, indexCount in
        guard let target = ptr?.assumingMemoryBound(to: Target.self), let vertices else { return }
        target.pointee.mesh = OrbitMesh(
          vertices: Data(bytes: vertices, count: count * MemoryLayout<DisplayVertex>.stride),
          indices: indices.map { Data(bytes: $0, count: indexCount * MemoryLayout<UInt32>.stride) },
          maps: target.pointee.maps)
      }
    var target = Target(job: self, width: w, height: h)
    let ok = withUnsafeMutablePointer(to: &target) { target in
      bytes.withUnsafeBytes { raw in
        script_preview_report(
          raw.bindMemory(to: UInt8.self).baseAddress, raw.count, UInt32(w), UInt32(h), target,
          { ptr in
            let job = ptr!.assumingMemoryBound(to: Target.self).pointee.job
            return job.lock.withLock { job.stopped }
          },
          { ptr, rgb, name, details in
            let t = ptr!.assumingMemoryBound(to: Target.self)
            let w = t.pointee.width
            let h = t.pointee.height
            let pixels = Data(bytes: rgb!, count: w * h * 3)
            guard let provider = CGDataProvider(data: pixels as CFData),
              let image = CGImage(
                width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 24, bytesPerRow: w * 3,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: [], provider: provider,
                decode: nil, shouldInterpolate: true, intent: .defaultIntent)
            else { return }
            t.pointee.picture = Picture(
              name: String(cString: name!), details: String(cString: details!), image: image,
              mesh: t.pointee.mesh)
          }, interactive ? receive : nil,
          { ptr, uv, count, tiles, side, layers in
            guard let uv, let tiles else { return }
            ptr?.assumingMemoryBound(to: Target.self).pointee.maps = OrbitMaps(
              uv: Data(bytes: uv, count: count * MemoryLayout<SIMD2<Float>>.stride),
              pixels: Data(bytes: tiles, count: side * side * layers * 4), side: side, count: layers)
          },
          { ptr, message in
            guard let message else { return }
            ptr?.assumingMemoryBound(to: Target.self).pointee.reason = String(cString: message)
          })
      }
    }
    return (ok ? target.picture : nil, target.reason)
  }
}

@objc(Thumbnail)
final class Thumbnail: QLThumbnailProvider {
  private static let mark: CGImage? = {
    guard let url = Bundle(for: Thumbnail.self).url(forResource: "Mark", withExtension: "png"),
      let image = CGImageSourceCreateWithURL(url as CFURL, nil)
    else { return nil }
    return CGImageSourceCreateImageAtIndex(image, 0, nil)
  }()

  override func provideThumbnail(
    for request: QLFileThumbnailRequest,
    _ handler: @escaping (QLThumbnailReply?, Error?) -> Void
  ) {
    let side = min(request.maximumSize.width, request.maximumSize.height)
    let n = min(512, max(1, Int(ceil(side * request.scale))))
    let url = request.fileURL
    DispatchQueue.global(qos: .userInitiated).async {
      guard let frame = try? Render().load(url, width: n, height: n).1 else {
        handler(nil, CocoaError(.fileReadCorruptFile))
        return
      }
      let reply = QLThumbnailReply(
        contextSize: NSSize(width: side, height: side),
        drawing: { ctx in
          // The bitmap can have more pixels than the requested size in points.
          let canvas = ctx.boundingBoxOfClipPath
          ctx.draw(frame.image, in: canvas)
          if let mark = Thumbnail.mark {
            let size = min(canvas.width, canvas.height)
            let edge = size * 0.25
            let inset = size * 0.035
            let badge = CGRect(
              x: canvas.maxX - edge - inset, y: canvas.minY + inset, width: edge, height: edge)
            ctx.setFillColor(gray: 1, alpha: 1)
            ctx.fillEllipse(in: badge)
            ctx.interpolationQuality = .high
            ctx.draw(mark, in: badge)
          }
          return true
        })
      reply.extensionBadge = ""
      handler(reply, nil)
    }
  }
}
