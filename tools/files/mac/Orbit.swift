import MetalKit
import simd

/// Redraw only when the camera or viewport changes. No file access on drag.
final class Orbit: MTKView {
  private var upload: MTLBuffer?
  private var indexBuffer: MTLBuffer?
  private var queue: MTLCommandQueue?
  private var pipeline: MTLRenderPipelineState?
  private var depth: MTLDepthStencilState?
  private var fit: Float = 1
  private let initial =
    simd_quatf(angle: 0.78, axis: SIMD3(1, 0, 0)) * simd_quatf(angle: -0.38, axis: SIMD3(0, 1, 0))
  private var last = NSPoint.zero
  private var angles = SIMD2<Float>.zero
  private var offset = SIMD2<Float>.zero
  private var zoom: Float = 1

  func show(_ model: OrbitMesh?) -> Bool {
    upload = nil
    indexBuffer = nil
    guard let model, !model.vertices.isEmpty, let device else { return false }
    let mesh = model.vertices
    if pipeline == nil {
      isPaused = true
      enableSetNeedsDisplay = true
      sampleCount = device.supportsTextureSampleCount(4) ? 4 : 1
      depthStencilPixelFormat = .depth32Float
      let descriptor = MTLRenderPipelineDescriptor()
      descriptor.rasterSampleCount = sampleCount
      descriptor.depthAttachmentPixelFormat = depthStencilPixelFormat
      let color = descriptor.colorAttachments[0]!
      color.pixelFormat = colorPixelFormat
      color.isBlendingEnabled = true
      color.sourceRGBBlendFactor = .sourceAlpha
      color.destinationRGBBlendFactor = .oneMinusSourceAlpha
      let z = MTLDepthStencilDescriptor()
      z.isDepthWriteEnabled = true
      z.depthCompareFunction = .less
      depth = device.makeDepthStencilState(descriptor: z)
      queue = device.makeCommandQueue()
      guard let lib = try? device.makeLibrary(source: Self.shader, options: nil) else {
        return false
      }
      descriptor.vertexFunction = lib.makeFunction(name: "orbit")
      descriptor.fragmentFunction = lib.makeFunction(name: "finish")
      pipeline = try? device.makeRenderPipelineState(descriptor: descriptor)
    }
    guard pipeline != nil, depth != nil, queue != nil else { return false }
    func buffer(_ data: Data) -> MTLBuffer? {
      data.withUnsafeBytes {
        device.makeBuffer(bytes: $0.baseAddress!, length: $0.count, options: .storageModeShared)
      }
    }
    if let indices = model.indices {
      guard let buffer = buffer(indices) else { return false }
      indexBuffer = buffer
    }
    upload = buffer(mesh)
    // A rotation preserves distance to the pivot. Fit the farthest vertex
    // once so the whole model can turn without changing camera scale.
    var radiusSquared: Float = 0
    mesh.withUnsafeBytes { bytes in
      for v in bytes.bindMemory(to: DisplayVertex.self) {
        let point = SIMD3(v.position.0, v.position.1, v.position.2)
        radiusSquared = max(radiusSquared, simd_length_squared(point))
      }
    }
    fit = radiusSquared > 0 ? 0.95 / sqrt(radiusSquared) : 1
    resetCamera()
    return upload != nil
  }

  private func resetCamera() {
    angles = .zero
    offset = .zero
    zoom = 1
    needsDisplay = true
  }

  override func resetCursorRects() { addCursorRect(bounds, cursor: .openHand) }
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func mouseDown(with event: NSEvent) {
    last = event.locationInWindow
    if event.clickCount == 2 { resetCamera() }
  }
  override func mouseDragged(with event: NSEvent) {
    drag(event, pan: event.modifierFlags.contains(.shift))
  }
  override func otherMouseDown(with event: NSEvent) {
    guard event.buttonNumber == 2 else { return super.otherMouseDown(with: event) }
    last = event.locationInWindow
  }
  override func otherMouseDragged(with event: NSEvent) {
    guard event.buttonNumber == 2 else { return super.otherMouseDragged(with: event) }
    drag(event, pan: true)
  }

  private func drag(_ event: NSEvent, pan: Bool) {
    let p = event.locationInWindow
    let delta = SIMD2(Float(p.x - last.x), Float(p.y - last.y))
    last = p
    if pan {
      // Window points to clip space. Apply after rotation and zoom for 1:1 dragging.
      offset += 2 * delta / SIMD2(Float(max(1, bounds.width)), Float(max(1, bounds.height)))
    } else {
      angles += delta * SIMD2(0.009, -0.009)
    }
    needsDisplay = true
  }

  private func changeScale(_ delta: CGFloat) {
    zoom = max(0.15, min(8, zoom * exp(Float(delta))))
    needsDisplay = true
  }
  override func magnify(with event: NSEvent) { changeScale(event.magnification) }
  override func scrollWheel(with event: NSEvent) {
    changeScale(event.scrollingDeltaY * (event.hasPreciseScrollingDeltas ? 0.006 : 0.08))
  }

  override func viewDidChangeEffectiveAppearance() {
    super.viewDidChangeEffectiveAppearance()
    needsDisplay = true
  }

  override func draw(_ dirtyRect: NSRect) {
    effectiveAppearance.performAsCurrentDrawingAppearance {
      if let bg = NSColor.paper.usingColorSpace(.sRGB) {
        clearColor = MTLClearColorMake(bg.redComponent, bg.greenComponent, bg.blueComponent, 1)
      }
    }
    guard let upload, let pipeline, let command = queue?.makeCommandBuffer(),
      let pass = currentRenderPassDescriptor, let drawable = currentDrawable,
      let encoder = command.makeRenderCommandEncoder(descriptor: pass)
    else { return }
    let aspect = Float(drawableSize.width / max(1, drawableSize.height))
    let pose =
      simd_quatf(angle: 0.78 + angles.y, axis: SIMD3(1, 0, 0))
      * simd_quatf(angle: angles.x - 0.38, axis: SIMD3(0, 1, 0))
    var rotation = simd_float3x3(pose * initial.inverse)
    let scale = zoom * fit * min(1, aspect)
    var camera = SIMD4(scale / aspect, scale, offset.x, offset.y)
    encoder.setRenderPipelineState(pipeline)
    encoder.setDepthStencilState(depth)
    encoder.setVertexBuffer(upload, offset: 0, index: 0)
    encoder.setVertexBytes(&camera, length: MemoryLayout.size(ofValue: camera), index: 1)
    encoder.setVertexBytes(&rotation, length: MemoryLayout.size(ofValue: rotation), index: 2)
    if let indexBuffer {
      encoder.drawIndexedPrimitives(
        type: .triangle, indexCount: indexBuffer.length / MemoryLayout<UInt32>.stride,
        indexType: .uint32, indexBuffer: indexBuffer, indexBufferOffset: 0)
    } else {
      encoder.drawPrimitives(
        type: .triangle, vertexStart: 0,
        vertexCount: upload.length / MemoryLayout<DisplayVertex>.stride)
    }
    encoder.endEncoding()
    command.present(drawable)
    command.commit()
  }

  private static let shader = """
    #include <metal_stdlib>
    using namespace metal;
    struct Corner { packed_float3 p, n; uchar4 color, surface; };
    struct Pixel { float4 p [[position]]; float3 n; float4 color; float2 finish; };
    vertex Pixel orbit(uint i [[vertex_id]], device const Corner *mesh [[buffer(0)]],
                       constant float4 &camera [[buffer(1)]], constant float3x3 &R [[buffer(2)]]) {
      Corner v = mesh[i];
      float3 p = R * float3(v.p);
      return {float4(p.xy*camera.xy + camera.zw, 0.5 - 0.02*p.z, 1), R * float3(v.n),
              float4(v.color)/255., float2(v.surface.xy)/100.};
    }
    fragment float4 finish(Pixel v [[stage_in]]) {
      float3 n = normalize(v.n);
      float m = v.finish.x, r = v.finish.y;
      float fill = 0.54 + 0.51 * saturate(dot(n,float3(-0.44,0.68,0.58)));
      float shine = (1.-0.76*r)*pow(saturate(dot(n,float3(-0.25,0.38,0.89056))),5.+80.*(1.-r)*(1.-r));
      float t = (2.*n.x*n.z-0.62)/(0.12+0.48*r);
      float gloss = 0.78*shine + 0.55*(1.-r)*exp(-t*t);
      float rim = (0.15 - 0.08*r)*pow(1.-saturate(abs(n.z)), 2.2);
      return float4(v.color.rgb*fill*(1.-0.24*m) + gloss*(0.22+m*v.color.rgb) + rim, v.color.a);
    }
    """
}
