import { createRequire } from 'node:module'
import { readFile, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'

// Only load CAD support when requested. The browser receives numeric geometry
// and the viewer, without the STEP text, filenames or the modeling kernel.
export async function viewStep(input, output, generator) {
  if (!/\.st(e)?p$/i.test(input) || !/\.html$/i.test(output))
    throw Error('Expected a .step or .stp input and a new .html output')
  let dist, occt
  try {
    dist = dirname(createRequire(import.meta.url).resolve('three-cad-viewer'))
    occt = await import('occt-wasm')
  } catch (error) {
    if (!['MODULE_NOT_FOUND', 'ERR_MODULE_NOT_FOUND'].includes(error.code)) throw error
    throw Error('Install optional viewer tools in this project with npm install -D occt-wasm@5.27.1 three-cad-viewer@5.2.2')
  }
  const text = await readFile(input, 'utf8')
  const kernel = await occt.OcctKernel.init()
  let data
  try {
    const model = kernel.importStep(text)
    const bb = kernel.getBoundingBox(model)
    const bodies = kernel.getSubShapes(model, 'solid')
    const parts = (bodies.length ? bodies : [model]).map(handle => {
      const mark = kernel.checkpoint()
      try { return encodeShape(kernel, handle) }
      finally { kernel.releaseSince(mark) }
    })
    data = JSON.stringify({ bb, parts, solid: bodies.length > 0 })
  } finally {
    kernel[Symbol.dispose]()
  }

  const file = name => readFile(join(dist, name), 'utf8')
  const [js, css, license, notices] = await Promise.all([
    'three-cad-viewer.min.js', 'three-cad-viewer.css', '../LICENSE', '../THIRD_PARTY_LICENSES'
  ].map(file))
  const inline = s => s.replace(/<\/script/gi, '<\\/script')
  const html = [
    '<!doctype html><html lang="en"><meta charset="utf-8">',
    '<meta name="generator" content="' + generator + '">',
    '<meta name="viewport" content="width=device-width,initial-scale=1"><title>STEP inspection</title>',
    '<style>', css, 'body{margin:0;overflow:hidden}</style><body><div id="cad"></div>',
    '<script type="text/plain">', inline(license), inline(notices), '</script>',
    '<script>', inline(js), '</script>',
    '<script>(', mount.toString(), ')(', inline(data), ')</script></body></html>'
  ].join('\n')
  await writeFile(output, html, { flag: 'wx' })
}

function encodeShape(k, body) {
  const mesh = k.meshShape(body, { linearDeflection: 0.035, angularDeflection: 0.22 })
  if (!mesh.indices.length) throw Error('No displayable faces in STEP shape')
  const wire = k.wireframe(body, { source: 'triangulation' })
  // Wire groups describe polylines in floats. The viewer expects segment pairs.
  const counts = (groups, offset) => Uint32Array.from({ length: groups.length / 3 },
    (_, i) => Math.max(0, groups[i * 3 + 1] / 3 - offset))
  const segments = counts(wire.edgeGroups, 1)
  const edges = new Float32Array(6 * segments.reduce((a, b) => a + b, 0))
  let cursor = 0
  segments.forEach((count, i) => {
    let p = wire.edgeGroups[3 * i]
    for (let j = 0; j < count; j++, p += 3, cursor += 6)
      edges.set(wire.points.subarray(p, p + 6), cursor)
  })
  const vertices = k.getSubShapes(body, 'vertex').flatMap(h => {
    const { x, y, z } = k.vertexPosition(h)
    return [x, y, z]
  })
  const faces = k.getSubShapes(body, 'face')
  const curves = k.getSubShapes(body, 'edge')
  const surface = ['plane', 'cylinder', 'cone', 'sphere', 'torus', 'bezier', 'bspline', 'revolution', 'extrusion', 'offset']
  const curve = ['line', 'circle', 'ellipse', 'hyperbola', 'parabola', 'bezier', 'bspline', 'offset']
  const type = (names, name) => names.includes(name) ? names.indexOf(name) : names.length
  const arrays = {
    vertices: mesh.positions, normals: mesh.normals, triangles: mesh.indices, edges,
    obj_vertices: new Float32Array(vertices), segments_per_edge: segments,
    triangles_per_face: counts(mesh.faceGroups, 0),
    face_types: Uint32Array.from(mesh.faceGroupsIndexed, i => type(surface, k.surfaceType(faces[i]))),
    edge_types: Uint8Array.from(wire.edgeGroupsIndexed, i => type(curve, k.curveType(curves[i])))
  }
  return Object.fromEntries(Object.entries(arrays).map(([key, value]) =>
    [key, [value.constructor.name, Buffer.from(value.buffer, value.byteOffset, value.byteLength).toString('base64')]]))
}

// Embedded in the generated page, so this function must be self-contained.
function mount({ bb, parts, solid }) {
  const types = { Float32Array, Uint32Array, Uint8Array }
  const loc = [[0, 0, 0], [0, 0, 0, 1]]
  const model = { version: 3, id: '/Model', name: 'Model', loc, bb, normal_len: 0 }
  model.parts = parts.map((part, i) => {
    const name = (solid ? 'Solid ' : 'Shape ') + (i + 1)
    const shape = {}
    for (const [key, [type, text]] of Object.entries(part)) {
      const raw = atob(text)
      const bytes = new Uint8Array(raw.length)
      for (let j = 0; j < bytes.length; j++) bytes[j] = raw.charCodeAt(j)
      shape[key] = new types[type](bytes.buffer)
    }
    return { version: 3, id: '/Model/' + name, name, type: 'shapes', subtype: solid ? 'solid' : 'face',
      state: [1, 1], loc, shape, color: '#b4c8da', alpha: 1, renderback: !solid, texture: null, bb: null, accuracy: null }
  })
  const options = { cadWidth: innerWidth, height: innerHeight, treeWidth: 230, theme: 'light',
    glass: true, tools: true, pinning: false, measureTools: false }
  const display = new CadViewer.Display(document.getElementById('cad'), options)
  const viewer = new CadViewer.Viewer(display, options, null)
  viewer.render(model, {}, { up: 'Z', control: 'orbit', ortho: true, collapse: 1 })
  function fit() {
    const { top, left } = document.querySelector('#cad canvas').getBoundingClientRect()
    viewer.resizeCadView(Math.max(1, innerWidth - 2 * left), options.treeWidth,
      Math.max(1, innerHeight - top - left), true)
  }
  fit()
  addEventListener('resize', fit)
}
