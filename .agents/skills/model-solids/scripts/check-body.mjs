// Screen a first body using inspect and the native, unmodified OBJ from the same build.
// Distances are in mm. No new geometry, image processing or modeling dependency.
import { createReadStream, readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'

const read = path => JSON.parse(readFileSync(path, 'utf8'))
const round = n => Math.round(n * 1000) / 1000
function requireThat(ok, message) {
  if (!ok) throw Error(message)
}

// The loft stack is local, even after placement. Use a conservative upper bound
// on the widest section so a small underside patch alone cannot reject a shell.
function endCheck(p) {
  const e = p.concentrated_ends
  if (!e) return null
  const rows = p.sections_mm ?? p.levels_mm
  const height = row => p.sections_mm ? row[0][2] : row[2]
  const stack = Math.abs(height(rows.at(-1)) - height(rows[0]))
  let span = 0
  for (const row of rows) {
    if (!p.sections_mm) span = Math.max(span, Math.hypot(row[0], row[1]))
    else {
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity
      for (const [x, y] of row) {
        x0 = Math.min(x0, x); x1 = Math.max(x1, x)
        y0 = Math.min(y0, y); y1 = Math.max(y1, y)
      }
      span = Math.max(span, Math.hypot(x1 - x0, y1 - y0))
    }
  }
  return { part: p.name, smaller: e.first_mm < e.last_mm ? 'first' : 'last',
    fraction: round(Math.min(e.first_mm, e.last_mm) / e.max_mm),
    stack_mm: round(stack), span_bound_mm: round(span), lengthwise: stack > span }
}

// Optional limits along the third axis are in world coordinates. The final
// extent follows the direction of the ordered cuts, even on mirrored parts.
function outlineCheck({ outline, cuts }) {
  if (outline === undefined) return
  const direction = Math.sign(cuts[1][0] - cuts[0][0])
  const range = r => Array.isArray(r) && r.length === 2 && r.every(Number.isFinite) && r[0] <= r[1]
  const valid = w => w === null || (w && typeof w === 'object' && Object.keys(w).length &&
    Object.entries(w).every(([k,r]) => ['width','low','high'].includes(k) && range(r) && (k !== 'width' || r[0] > 0)))
  requireThat(outline && typeof outline === 'object' && !Array.isArray(outline) &&
    Object.keys(outline).every(k => ['sections','end'].includes(k)) &&
    (outline.end === undefined || range(outline.end)) &&
    Array.isArray(outline.sections) && outline.sections.length === cuts.length && outline.sections.every(valid) &&
    cuts.every(([at], i) => !i || (at - cuts[i - 1][0]) * direction > 0),
    'For outline use ordered cuts, one set of width, low or high ranges or null per cut, and optional end range')
  return direction
}

function prepare(plan, parts) {
  const { names, end, axis, depth, cuts, volume, datum, offsets, evidence = 'estimated' } = plan
  requireThat(evidence === 'measured' || evidence === 'estimated', 'Use measured or estimated evidence')
  const a = ['x','y','z'].indexOf(axis), b = ['x','y','z'].indexOf(depth)
  requireThat(a >= 0 && b >= 0 && a !== b, 'Use different axis and depth directions (x, y or z)')
  requireThat(end === 'broad' || end === 'point', 'Specify broad or point from the reference')
  requireThat(Array.isArray(names) && names.length && new Set(names).size === names.length, 'List distinct part names')
  const selected = names.map(name => {
    const part = parts.get(name)
    requireThat(part, 'Missing inspect part ' + name)
    return part
  })
  requireThat(Array.isArray(cuts) && cuts.length >= 3 && cuts.every(c =>
    Array.isArray(c) && c.length === 3 && c.every(Number.isFinite) && c[1] > 0 && c[2] >= c[1]) &&
    new Set(cuts.map(c => c[0])).size === cuts.length, 'Give three or more distinct [position,minDepth,maxDepth] cuts in mm')
  const direction = outlineCheck(plan)
  const lateral = 3 - a - b
  let extent = -Infinity
  // Measure inward from a named face in the same world frame. Cuts run root to tip.
  let origin = null
  const sign = datum?.face === 'max' ? -1 : 1
  if (datum !== undefined) {
    requireThat(parts.has(datum?.name) && ['min','max'].includes(datum.face), 'Specify datum name and min or max face')
  }
  if (offsets !== undefined) {
    requireThat(datum && Array.isArray(offsets) && offsets.length === cuts.length && offsets.every(r =>
      Array.isArray(r) && r.length === 2 && r.every(Number.isFinite) && r[0] <= r[1]),
      'Give a datum and one [min,max] midpoint offset per cut')
  }
  // Optional surface windows in root-to-tip order, measured inward from the datum.
  // A hidden cut carries no height constraint. Its geometry is still reported.
  const { profile } = plan
  if (profile !== undefined) {
    const step = Math.sign(cuts[1][0] - cuts[0][0])
    requireThat(datum && Array.isArray(profile) && profile.length === cuts.length &&
      profile.every(w => w === null || (Array.isArray(w) && w.length === 4 &&
        w.every(Number.isFinite) && w[0] <= w[1] && w[2] <= w[3] && w[0] <= w[3])) &&
      cuts.every(([at], i) => i === 0 || (at - cuts[i - 1][0]) * step > 0),
      'For profile use a datum, ordered cuts and [nearMin,nearMax,farMin,farMax] or null per cut')
  }
  function sample(v) {
    if (origin === null || sign * v[b] < sign * origin) origin = v[b]
  }
  // Use the sum only for a comparable partition. Overlapping solids double-count material.
  const sum = selected.every(p => Number.isFinite(p.volume_mm3))
    ? selected.reduce((total, p) => total + p.volume_mm3, 0) : null
  if (volume !== undefined) {
    requireThat(Array.isArray(volume) && volume.length === 2 && volume.every(Number.isFinite) &&
      volume[0] > 0 && volume[1] >= volume[0] && sum !== null, 'Need [min,max] volume in mm³ and measured parts')
  }
  const volumeFits = volume === undefined || (sum >= volume[0] && sum <= volume[1])
  const ends = selected.map(endCheck).filter(Boolean)
  const stations = cuts.map(([at, min, max]) => ({ at, min, max, lo: Infinity, hi: -Infinity, low: Infinity, high: -Infinity }))
  // Intersect polygon edges without introducing any triangulation diagonals.
  function edge(u, v) {
    if (direction) extent = Math.max(extent, direction * u[a])
    for (const s of stations) {
      if ((u[a] <= s.at) === (v[a] <= s.at)) continue
      const d = u[b] + (v[b] - u[b]) * (s.at - u[a]) / (v[a] - u[a])
      s.lo = Math.min(s.lo, d); s.hi = Math.max(s.hi, d)
      if (direction) {
        const x = u[lateral] + (v[lateral] - u[lateral]) * (s.at - u[a]) / (v[a] - u[a])
        s.low = Math.min(s.low, x); s.high = Math.max(s.high, x)
      }
    }
  }
  const mesh = { peak: 0, crowded: 0 }
  function result() {
    const sections = stations.map(({ at, min, max, lo, hi }, i) => {
      if (!(hi >= lo)) return { at, min, max, depth_mm: null, fits: false }
      const mid = (lo + hi) / 2
      const s = { at, min, max, depth_mm: round(hi - lo), fits: hi - lo >= min && hi - lo <= max,
        low_mm: round(lo), high_mm: round(hi), mid_mm: round(mid) }
      if (datum) {
        const offset = sign * (mid - origin)
        s.offset_mm = round(offset)
        if (offsets) s.offset_fits = offset >= offsets[i][0] && offset <= offsets[i][1]
        if (profile) {
          const near = sign * ((sign > 0 ? lo : hi) - origin)
          const far = sign * ((sign > 0 ? hi : lo) - origin)
          const w = profile[i]
          s.near_mm = round(near)
          s.far_mm = round(far)
          s.profile_fits = w === null ? null : near >= w[0] && near <= w[1] && far >= w[2] && far <= w[3]
        }
      }
      return s
    })
    // A change of secant angle measures the bend across three cuts, not a local radius.
    if (profile) {
      const slope = (u, v, key) => Math.atan2(sign * (v[key] - u[key]), Math.abs(v.at - u.at))
      for (let i = 1; i + 1 < stations.length; i++) {
        const [l, m, r] = stations.slice(i - 1, i + 2)
        if (![l, m, r].every(v => v.hi > v.lo)) continue
        const turn = key => round((slope(m, r, key) - slope(l, m, key)) * 180 / Math.PI)
        sections[i].near_turn_deg = turn(sign > 0 ? 'lo' : 'hi')
        sections[i].far_turn_deg = turn(sign > 0 ? 'hi' : 'lo')
      }
    }
    let outline
    if (direction) {
      const inside = (x, [min,max]) => x >= min && x <= max
      const end = direction * extent
      const limits = plan.outline
      outline = { axis: 'xyz'[lateral], end_mm: round(end), end_fits: limits.end ? inside(end, limits.end) : null,
        sections: stations.map(({ at, low, high }, i) => {
          if (high < low) return { at, fits: false }
          const values = { low, high, width: high - low }
          const w = limits.sections[i]
          return { at, low_mm: round(low), high_mm: round(high), width_mm: round(values.width),
            fits: w && Object.entries(w).every(([k,r]) => inside(values[k],r)) }
        }) }
    }
    const rebuild = end === 'broad' && ends.some(e => e.lengthwise)
    const within_limits = !rebuild && volumeFits &&
      (!outline || (outline.end_fits !== false && outline.sections.every(s => s.fits !== false))) &&
      sections.every(s => s.fits && s.offset_fits !== false && s.profile_fits !== false)
    const incomplete = stations.some(s => !(s.hi > s.lo))
    const placement = datum && { datum, origin_mm: round(origin), offsets,
      drop_mm: incomplete ? null : round(sections.at(-1).offset_mm - sections[0].offset_mm) }
    const reject = rebuild || incomplete || (evidence === 'measured' && !within_limits)
    const review = evidence === 'estimated' || profile?.includes(null) || plan.outline?.sections.includes(null) || (end === 'broad' && mesh.crowded > 0)
    return { names, end, axis, depth, ends, sections, rebuild, evidence, mesh, outline, ...placement,
      within_limits, decision: reject ? 'reject' : review ? 'review' : 'pass',
      sum_mm3: sum === null ? null : round(sum), volume, volume_fits: volume === undefined ? null : volumeFits }
  }
  return { names, mesh, datum, sample, edge, result }
}

async function check([inspection, obj, plans]) {
  requireThat(plans, 'Usage: node check-body.mjs inspect.json body.obj plan.json')
  const parts = new Map(read(inspection).parts.map(p => [p.name, p]))
  const list = read(plans)
  requireThat(Array.isArray(list) && list.length, 'Expected a list of body checks')
  const checks = list.map(plan => prepare(plan, parts))
  const missing = new Set(checks.flatMap(c => c.datum ? [...c.names, c.datum.name] : c.names))
  let active = [], anchors = [], vertices = [], count = 0, offset = 0, name
  // Count neighbours once per OBJ index, within one part. Do not weld seams,
  // count shared edges twice or introduce diagonals into the exported polygons.
  function finishPart() {
    for (const v of vertices) {
      if (!v.neighbours) continue
      const degree = v.neighbours.size
      for (const { mesh } of active) {
        if (degree >= 12) mesh.crowded++
        if (degree > mesh.peak) Object.assign(mesh, { peak: degree, part: name, point_mm: v.map(round) })
      }
    }
  }
  for await (const line of createInterface({ input: createReadStream(obj), crlfDelay: Infinity })) {
    if (line.startsWith('o ')) {
      finishPart()
      name = line.slice(2).trim()
      active = checks.filter(c => c.names.includes(name))
      anchors = checks.filter(c => c.datum?.name === name)
      vertices = []; offset = count + 1
    } else if (line.startsWith('v ')) {
      count++
      if (active.length || anchors.length) vertices.push(line.slice(2).trim().split(/\s+/).map(Number))
    } else if ((active.length || anchors.length) && line.startsWith('f ')) {
      const face = line.slice(2).trim().split(/\s+/).map(s => vertices[Number(s.split('/')[0]) - offset])
      requireThat(face.length >= 3 && face.every(v => v?.length === 3 && v.every(Number.isFinite)), 'Expected native OBJ faces in ' + name)
      missing.delete(name)
      let u = face.at(-1)
      for (const v of face) {
        if (active.length) {
          if (!u.neighbours) u.neighbours = new Set()
          if (!v.neighbours) v.neighbours = new Set()
          u.neighbours.add(v)
          v.neighbours.add(u)
        }
        for (const c of anchors) c.sample(v)
        for (const c of active) c.edge(u, v)
        u = v
      }
    }
  }
  finishPart()
  requireThat(!missing.size, 'Missing OBJ faces for ' + [...missing].join(', '))
  const results = checks.map(c => c.result())
  console.log(JSON.stringify(results, null, 2))
  if (results.some(r => r.decision === 'reject')) process.exitCode = 1
}
check(process.argv.slice(2)).catch(e => { console.error(e.message); process.exitCode = 2 })
