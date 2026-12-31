// Screen a first body using inspect and the native, unmodified OBJ from the same build.
// Distances are in mm. No new geometry, image processing or modeling dependency.
import { createReadStream, readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'

const read = path => JSON.parse(readFileSync(path, 'utf8'))
const round = n => Math.round(n * 1000) / 1000
function requireThat(ok, message) {
  if (!ok) throw Error(message)
}

// A spline can crowd its end well before the engine's severe 8:1
// warning. Screen 4:1 compression only with exposed OBJ evidence.
function closingSection(p) {
  if (!p.spline || !p.sections_mm?.length) return null
  const lengths = p.sections_mm.map(row => row.reduce((s, [x, y], i) => {
    const prev = row.at(i - 1)
    return s + Math.hypot(x - prev[0], y - prev[1])
  }, 0))
  const first = lengths[0], last = lengths.at(-1)
  const max = lengths.reduce((a, b) => Math.max(a, b))
  return 4 * Math.min(first, last) < max ? { first_mm: first, last_mm: last, max_mm: max } : null
}

// The loft stack is local, even after placement. Use a conservative upper bound
// on the widest section so a small underside patch alone cannot reject a shell.
function endCheck(p, groups, lateral, axis, tip, other = false) {
  const e = p.concentrated_ends ?? closingSection(p)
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
  // A short loft can close on the visible flank. Follow its local stack
  // through nested placements, including reflections. Offsets do not rotate it.
  let first = e.first_mm < e.last_mm
  const sign = Math.sign(height(rows.at(-1)) - height(rows[0]))
  let normal = [0, 0, first ? -sign : sign]
  let parent = p.parent
  for (let left = groups.size; parent; left--) {
    const g = groups.get(parent)
    requireThat(left > 0 && g?.axes?.length === 3, 'Invalid placement chain for ' + p.name)
    normal = [0, 1, 2].map(i => g.axes.reduce((v, axis, j) => v + axis[i] * normal[j], 0))
    parent = g.parent
  }
  // When both ends shrink, the smaller one may be buried at the root.
  // Check the outward end even if the root is narrower.
  if (tip && normal[axis] * tip < -1 + 1e-9 && p.spline &&
      4 * Math.max(e.first_mm, e.last_mm) < e.max_mm) {
    normal = normal.map(v => -v)
    first = !first
  }
  if (other) {
    if (!tip || !p.spline || 4 * Math.max(e.first_mm, e.last_mm) >= e.max_mm ||
        Math.abs(normal[axis]) > 1 - 1e-9) return null
    normal = normal.map(v => -v)
    first = !first
  }
  return { part: p.name, face_normal: tip ? normal : undefined, smaller: first ? 'first' : 'last',
    axial: Math.abs(normal[axis]) > 1 - 1e-9 ? Math.sign(normal[axis]) : undefined,
    side_normal: Math.abs(normal[lateral]) > Math.SQRT1_2 ? normal.map(round) : undefined,
    fraction: round((first ? e.first_mm : e.last_mm) / e.max_mm),
    stack_mm: round(stack), span_bound_mm: round(span), lengthwise: !!p.concentrated_ends && stack > span }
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

// Project the section edges onto the width axis. Only genuine lateral
// gaps split an envelope. These are spans, not connected solid counts.
function lateralSpans(edges, areaBetween) {
  const bands = []
  for (const [[x, z], [y, w]] of edges.sort((a, b) => a[0][0] - b[0][0])) {
    const last = bands.at(-1)
    if (!last || x > last.hi + 1e-7) {
      bands.push({ lo: x, hi: y, bottom: Math.min(z, w), top: Math.max(z, w) })
    } else {
      last.hi = Math.max(last.hi, y)
      last.bottom = Math.min(last.bottom, z, w)
      last.top = Math.max(last.top, z, w)
    }
  }
  if (bands.length > 1) return bands.map(({ lo, hi, bottom, top }) => ({
    from_mm: round(lo), to_mm: round(hi), width_mm: round(hi - lo),
    low_mm: round(bottom), high_mm: round(top), depth_mm: round(top - bottom),
    filled_mm2: areaBetween(lo, hi)
  }))
}

// Optional second pass over the complete assembly. Intersect rows with the
// polygon edges, then pair crossings along depth. Half-open spans count a
// shared edge once. Filled length excludes cavities and counts overlaps once.
function occupancy(names, a, b, cuts, n = 80, region) {
  const selected = new Set(names), c = 3 - a - b
  const cells = new Map()
  const edges = cuts.map(() => [])
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity
  let dx, dy, hits = 0
  function bound(v) {
    x0 = Math.min(x0, v[a]); x1 = Math.max(x1, v[a])
    y0 = Math.min(y0, v[c]); y1 = Math.max(y1, v[c])
  }
  function start() {
    if (region) {
      x0 = region.min[a]; x1 = region.max[a]
      y0 = region.min[c]; y1 = region.max[c]
    }
    dx = (x1 - x0) / n; dy = (y1 - y0) / n
    requireThat(dx > 0 && dy > 0 && Number.isFinite(dx * dy), 'Occupancy needs a solid footprint')
  }
  // A vertex can coincide with a sample. Compare in world coordinates,
  // matching row() even if the inverse transform rounded past a half cell.
  function first(v, base, step) {
    const i = Math.max(0, Math.min(n, Math.ceil((v - base) / step - 0.5)))
    if (i < n && base + (i + 0.5) * step < v) return i + 1
    if (i > 0 && base + (i - 0.5) * step >= v) return i - 1
    return i
  }
  function row(name, vertices, i, at) {
    const line = []
    let u = vertices.at(-1)
    for (const v of vertices) {
      if ((u[a] <= at) !== (v[a] <= at)) {
        // Neighbours traverse the same edge in opposite directions. Use
        // identical arithmetic on both sides when a sample lies on it.
        const [l, h] = u[a] < v[a] ? [u, v] : [v, u]
        const t = (at - l[a]) / (h[a] - l[a])
        line.push([l[c] + t * (h[c] - l[c]), l[b] + t * (h[b] - l[b])])
      }
      u = v
    }
    line.sort((p, q) => p[0] - q[0])
    for (let k = 0; k < line.length; k += 2) {
      const [l, z] = line[k], [r, w] = line[k + 1]
      if (i >= n) edges[i - n].push([line[k], line[k + 1]])
      const end = first(r, y0, dy)
      for (let j = first(l, y0, dy); j < end; j++) {
        const index = i * n + j
        if (!cells.has(index)) cells.set(index, new Map())
        const ray = cells.get(index)
        if (!ray.has(name)) ray.set(name, [])
        requireThat(++hits <= 400000 && ray.size <= 128, 'Too many crossings. Check a smaller assembly')
        ray.get(name).push(z + (w - z) * ((y0 + (j + 0.5) * dy - l) / (r - l)))
      }
    }
  }
  function face(name, vertices) {
    if (region && !selected.has(name)) return
    let lo = Infinity, hi = -Infinity
    for (const v of vertices) {
      lo = Math.min(lo, v[a]); hi = Math.max(hi, v[a])
    }
    if (hi <= x0 || lo >= x1) return
    const end = first(hi, x0, dx)
    for (let i = first(lo, x0, dx); i < end; i++) row(name, vertices, i, x0 + (i + 0.5) * dx)
    if (selected.has(name)) cuts.forEach(([at], k) => {
      if (lo <= at && at < hi) row(name, vertices, n + k, at)
    })
  }
  function result(sections) {
    const area = cuts.map(() => 0), pairs = new Map()
    const rows = cuts.map(() => [])
    let volume = 0, unresolved = 0
    for (const [index, ray] of cells) {
      const i = Math.floor(index / n), spans = []
      let odd = false
      for (const [part, depths] of ray) {
        if (depths.length % 2) { odd = true; continue }
        depths.sort((p, q) => p - q)
        for (let k = 0; k < depths.length; k += 2)
          spans.push({ part, lo: depths[k], hi: depths[k + 1], own: selected.has(part) })
      }
      if (odd) unresolved++
      spans.sort((p, q) => p.lo - q.lo)
      let last = -Infinity, filled = 0
      for (const [k, p] of spans.entries()) {
        if (p.own) {
          // Clip paired crossings, never the faces. A part passing right
          // through a fixed measurement box contributes its enclosed span.
          const lo = region ? Math.max(region.min[b], p.lo) : p.lo
          const hi = region ? Math.min(region.max[b], p.hi) : p.hi
          filled += Math.max(0, hi - Math.max(last, lo))
          last = Math.max(last, p.hi)
        }
        if (region || i >= n) continue
        for (let m = k + 1; m < spans.length && spans[m].lo < p.hi; m++) {
          const q = spans[m], length = Math.min(p.hi, q.hi) - q.lo
          if (!(p.own || q.own) || length <= 1e-7) continue
          const parts = [p.part, q.part].sort(), key = JSON.stringify(parts)
          if (!pairs.has(key)) pairs.set(key, { parts, mm3: 0, depth_mm: 0, point_mm: [] })
          const pair = pairs.get(key)
          pair.mm3 += length * dx * dy
          if (length > pair.depth_mm) {
            pair.depth_mm = length
            pair.point_mm[a] = x0 + (i + 0.5) * dx
            pair.point_mm[c] = y0 + (index % n + 0.5) * dy
            pair.point_mm[b] = q.lo + length / 2
          }
        }
      }
      if (i >= n) {
        area[i - n] += filled * dy
        rows[i - n][index % n] = odd ? NaN : filled * dy
      } else volume += filled * dx * dy
    }
    sections.forEach((s, k) => {
      s.filled_mm2 = round(area[k])
      // Reuse the same union samples as the whole cut. An unresolved
      // crossing or a band between rays gives no reliable local area.
      const spans = lateralSpans(edges[k], (lo, hi) => {
        const start = first(lo, y0, dy), end = first(hi, y0, dy)
        let sum = 0
        for (let j = start; j < end; j++) sum += rows[k][j] ?? 0
        return start < end && Number.isFinite(sum) ? round(sum) : null
      })
      if (spans) s.width_spans = spans
    })
    const overlaps = [...pairs.values()].sort((p, q) => q.mm3 - p.mm3).map(p => ({
      parts: p.parts, mm3: round(p.mm3), depth_mm: round(p.depth_mm), point_mm: p.point_mm.map(round)
    }))
    return { estimated_mm3: round(volume), pitch_mm: [round(dx), round(dy)], unresolved_rays: unresolved, overlaps }
  }
  return { bound, start, face, result }
}

function prepare(plan, parts, groups, checkpoint) {
  // Without a scale, measure actual sections without inventing acceptance limits.
  const positions = Array.isArray(plan.cuts) && plan.cuts.every(Number.isFinite)
  if (positions) plan = { ...plan, cuts: plan.cuts.map(at => [at]) }
  const { names, end, axis, depth, cuts, volume, datum, offsets, evidence = 'estimated' } = plan
  if (positions) requireThat(evidence === 'estimated' && cuts.every(([at], i) =>
    !i || (at - cuts[i-1][0]) * (cuts[1][0] - cuts[0][0]) > 0),
    'Positions alone require ordered cuts with estimated evidence')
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
    positions || Array.isArray(c) && c.length === 3 && c.every(Number.isFinite) && c[1] > 0 && c[2] >= c[1]) &&
    new Set(cuts.map(c => c[0])).size === cuts.length, 'Give three or more distinct [position,minDepth,maxDepth] cuts in mm')
  requireThat(plan.occupancy === undefined || typeof plan.occupancy === 'boolean', 'Use true or false for occupancy')
  const scan = plan.occupancy ? occupancy(names, a, b, cuts) : null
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
  const { profile, turns } = plan
  // A control can hide one edge while the other remains measurable.
  const band = (a, b) => a === null && b === null || Number.isFinite(a) && Number.isFinite(b) && a <= b
  const windows = rows => Array.isArray(rows) && rows.length === cuts.length && rows.every(w =>
    w === null || Array.isArray(w) && w.length === 4 && band(w[0], w[1]) && band(w[2], w[3]))
  const inside = (value, w, i) => w[i] === null || value >= w[i] && value <= w[i + 1]
  if (profile !== undefined) {
    const step = Math.sign(cuts[1][0] - cuts[0][0])
    requireThat(datum && windows(profile) &&
      profile.every(w => !w || w[0] === null || w[3] === null || w[0] <= w[3]) &&
      cuts.every(([at], i) => i === 0 || (at - cuts[i - 1][0]) * step > 0),
      'For profile use a datum, ordered cuts and [nearMin,nearMax,farMin,farMax] or null per cut')
  }
  if (turns !== undefined) {
    requireThat(profile && windows(turns) && turns[0] === null && turns.at(-1) === null &&
      turns.every(w => !w || w.every(v => v === null || Math.abs(v) <= 180)),
      'Use turns with a profile, degree ranges on interior cuts and null at both ends')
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
  // A short closing loft can pinch an otherwise broad shell. Corroborate
  // the small CAD section with actual OBJ vertices at the exposed end.
  const tip = Math.sign(cuts.at(-1)[0] - cuts[0][0])
  if (checkpoint) requireThat(cuts.every(([at], i) => !i || (at - cuts[i - 1][0]) * tip > 0),
    'Order checkpoint cuts from root to tip')
  const ends = selected.map(p => endCheck(p, groups, lateral, a, checkpoint && tip)).filter(Boolean)
  // A transverse stack can terminate on the exposed flank, even on
  // separate halves of one housing. Count rails that actually reach the
  // supporting plane. Extra vertices inside a flat cap are not rails.
  const flanks = new Map()
  if (checkpoint && end === 'broad') {
    for (const p of selected) {
      const other = endCheck(p, groups, lateral, a, tip, true)
      if (other) ends.push(other)
    }
    for (const e of ends) {
      if (e.axial) continue
      const [x,y,z] = e.face_normal
      const key = e.face_normal.join(',')
      if (!flanks.has(key)) flanks.set(key, {
        dot: v => x * v[0] + y * v[1] + z * v[2], extreme: -Infinity, parts: new Map()
      })
      flanks.get(key).parts.set(e.part, e)
    }
    requireThat(flanks.size <= 16, 'Split the plan into groups of up to 16 closing directions')
  }
  let extreme = -Infinity
  const terminal = new Map(ends.filter(e => e.axial === tip).map(e => [e.part, e]))
  function vertex(name, v) {
    for (const f of flanks.values()) {
      const h = f.dot(v)
      if (h > f.extreme) f.extreme = h
      const e = f.parts.get(name)
      if (!e || h < f.extreme - 1e-7) continue
      if (e.at === undefined || h > e.at + 1e-7) {
        e.at = h
        e.rim_vertices = 0
      }
      for (const u of v.neighbours) if (f.dot(u) < h - 1e-7) {
        e.rim_vertices++
        break
      }
    }
    const at = tip * v[a]
    if (at > extreme) extreme = at
    const e = terminal.get(name)
    if (!e || at < extreme - 1e-7) return
    if (e.at === undefined || at > e.at + 1e-7) {
      e.at = at
      e.cap_vertices = 0
    }
    e.cap_vertices++
  }
  const stations = cuts.map(([at, min, max]) => ({ at, min, max, lo: Infinity, hi: -Infinity, low: Infinity, high: -Infinity }))
  // Intersect polygon edges without introducing any triangulation diagonals.
  function edge(u, v) {
    if (scan) scan.bound(u)
    if (direction) extent = Math.max(extent, direction * u[a])
    for (const s of stations) {
      if ((u[a] <= s.at) === (v[a] <= s.at)) continue
      const d = u[b] + (v[b] - u[b]) * (s.at - u[a]) / (v[a] - u[a])
      s.lo = Math.min(s.lo, d); s.hi = Math.max(s.hi, d)
      if (direction || scan) {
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
      const s = { at, min, max, depth_mm: round(hi - lo), fits: positions ? null : hi - lo >= min && hi - lo <= max,
        low_mm: round(lo), high_mm: round(hi), mid_mm: round(mid) }
      if (scan) s.width_mm = round(stations[i].high - stations[i].low)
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
          s.profile_fits = !w || w[0] === null && w[2] === null ? null : inside(near, w, 0) && inside(far, w, 2)
          if (w) {
            // Signed excess beyond the closest bound. Positive points inward.
            const miss = (d, i) => w[i] === null ? null : round(d - Math.max(w[i], Math.min(d, w[i + 1])))
            s.near_error_mm = miss(near, 0)
            s.far_error_mm = miss(far, 2)
          }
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
        const turn = key => (slope(m, r, key) - slope(l, m, key)) * 180 / Math.PI
        const near = turn(sign > 0 ? 'lo' : 'hi'), far = turn(sign > 0 ? 'hi' : 'lo')
        sections[i].near_turn_deg = round(near)
        sections[i].far_turn_deg = round(far)
        const w = turns?.[i]
        if (w) sections[i].turn_fits = inside(near, w, 0) && inside(far, w, 2)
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
    for (const e of terminal.values()) {
      if (!(e.at >= extreme - 1e-7)) e.cap_vertices = 0
      delete e.at
    }
    for (const f of flanks.values()) for (const e of f.parts.values()) {
      if (!(e.at >= f.extreme - 1e-7)) e.rim_vertices = 0
      delete e.at
    }
    if (checkpoint) for (const e of ends) e.face_normal = e.face_normal.map(round)
    const rebuild = end === 'broad' && ends.some(pinched)
    const within_limits = !rebuild && volumeFits &&
      (!outline || (outline.end_fits !== false && outline.sections.every(s => s.fits !== false))) &&
      sections.every(s => s.fits && s.offset_fits !== false && s.profile_fits !== false && s.turn_fits !== false)
    const incomplete = stations.some(s => !(s.hi > s.lo))
    const placement = datum && { datum, origin_mm: round(origin), offsets,
      drop_mm: incomplete ? null : round(sections.at(-1).offset_mm - sections[0].offset_mm) }
    const reject = rebuild || incomplete || (evidence === 'measured' && !within_limits)
    const checkSide = end === 'broad' && (mesh.crowded > 0 || ends.some(e => e.side_normal))
    const review = scan || evidence === 'estimated' || profile?.some(w => !w || w.includes(null)) || plan.outline?.sections.includes(null) || checkSide
    return { names, end, axis, depth, ends, sections, occupancy: scan?.result(sections), rebuild, evidence, mesh, outline, ...placement,
      within_limits: positions && !reject ? null : within_limits, decision: reject ? 'reject' : review ? 'review' : 'pass',
      sum_mm3: sum === null ? null : round(sum), volume, volume_fits: volume === undefined ? null : volumeFits }
  }
  return { names, mesh, datum, sample, edge, scan, result, vertex: terminal.size || flanks.size ? vertex : null }
}

// Native OBJ indices span objects. Only keep vertices for one object at a time.
async function walk(obj, begin, visit, finish = () => {}) {
  let vertices = [], count = 0, offset = 0, name, include
  for await (const line of createInterface({ input: createReadStream(obj), crlfDelay: Infinity })) {
    if (line.startsWith('o ')) {
      finish(vertices, name)
      name = line.slice(2).trim()
      include = begin(name)
      vertices = []; offset = count + 1
    } else if (line.startsWith('v ')) {
      count++
      if (include) {
        const v = line.slice(2).trim().split(/\s+/).map(Number)
        v.id = count
        vertices.push(v)
      }
    } else if (include && line.startsWith('f ')) {
      const face = line.slice(2).trim().split(/\s+/).map(s => vertices[Number(s.split('/')[0]) - offset])
      requireThat(face.length >= 3 && face.every(v => v?.length === 3 && v.every(Number.isFinite)), 'Expected native OBJ faces in ' + name)
      visit(name, face)
    }
  }
  finish(vertices, name)
}

// A high incident count can also be a curved pole or an open boundary.
// Follow one oriented cycle of triangles in the plane through the center.
// OBJ coordinates are in mm and may be rotated out of the design plane.
function flatFan(v, count) {
  const rim = v.rim
  if (rim.size !== count) return false
  const start = rim.keys().next().value
  let a = start, normal
  for (let i = 0; i < count; i++) {
    const b = rim.get(a)
    if (!b || (i && a === start)) return false
    const x = a[0]-v[0], y = a[1]-v[1], z = a[2]-v[2]
    const u = b[0]-v[0], t = b[1]-v[1], w = b[2]-v[2]
    const nx = y*w-z*t, ny = z*u-x*w, nz = x*t-y*u
    if (!normal) {
      const length = Math.hypot(nx, ny, nz)
      if (!length) return false
      normal = [nx / length, ny / length, nz / length]
    }
    const [p, q, r] = normal
    if (nx*p + ny*q + nz*r <= 0 || Math.abs(u*p + t*q + w*r) > 1e-7) return false
    a = b
  }
  return a === start
}

const pinched = end => end.lengthwise || end.cap_vertices >= 12 ||
  (end.side_normal && end.fraction <= 0.125 && end.rim_vertices >= 12)

// Put the actionable faces before the detailed cut data. Small ends on
// the underside or at hidden joints need inspection, never an automatic veto.
function closures(results) {
  return results.filter(r => r.end === 'broad').flatMap(r => r.ends.map(e => ({
    part: e.part, action: pinched(e) ? 'rebuild' : 'inspect',
    outward_xyz: e.face_normal, section: e.smaller, perimeter_fraction: e.fraction,
    tip_vertices: e.cap_vertices, exposed_rails: e.rim_vertices
  })))
}

// Frozen photo frames. Intersect projected polygons, then union only touching
// spans. An occluded edge, a missing seed or a distant object cannot fill a gap.
function selection(names, parts) {
  requireThat(Array.isArray(names) && names.length && names.every(name => parts.has(name)) &&
    new Set(names).size === names.length, 'List distinct part paths from inspect')
  return new Set(names)
}

// The same world-space box and ray positions can be reused after edits,
// even when the overall bounds change. No inference from a photograph.
function localVolumes(regions = [], parts) {
  requireThat(Array.isArray(regions) && regions.length <= 8, 'Expected at most eight regions')
  const ids = new Set()
  const point = p => Array.isArray(p) && p.length === 3 && p.every(Number.isFinite)
  return regions.map(({ id, names, min, max }) => {
    requireThat(typeof id === 'string' && id.trim() && !ids.has(id) && point(min) && point(max) &&
      min.every((x,i) => max[i] > x && Number.isFinite(max[i] - x)), 'Invalid region id or XYZ bounds')
    ids.add(id)
    const scan = occupancy(selection(names, parts), 0, 2, [], 80, { min, max })
    return { ...scan, read() {
      const { estimated_mm3, pitch_mm, unresolved_rays } = scan.result([])
      return { id, names, min, max, pitch_mm, unresolved_rays, estimated_mm3: unresolved_rays ? null : estimated_mm3 }
    } }
  })
}

function projections(plan, parts) {
  const { views } = plan
  requireThat(plan.version === 1 && plan.evidence === 'estimated' &&
    Array.isArray(views) && views.length && views.length <= 8, 'Expected 1–8 estimated photo views')
  const ids = new Set()
  const pair = x => Array.isArray(x) && x.length === 2 && x.every(Number.isFinite) && x[0] <= x[1]
  const dot = (row, v) => row[0] * v[0] + row[1] * v[1] + row[2] * v[2] + row[3]
  const label = s => typeof s === 'string' && s.trim().length > 0
  const keys = ['low', 'high', 'width']
  return views.map(({ id, matrix, cuts, names: paths }) => {
    const selected = paths === undefined ? null : selection(paths, parts)
    requireThat(label(id) && !ids.has(id) && Array.isArray(matrix) && [2, 3].includes(matrix.length)
      && matrix.every(row => Array.isArray(row) && row.length === 4 && row.every(Number.isFinite))
      && Array.isArray(cuts) && cuts.length && cuts.length <= 32, 'Invalid camera or cut list')
    ids.add(id)
    const [u, v, w = [0, 0, 0, 1]] = matrix
    const independent = (i, j, k) => u[i] * (v[j]*w[k] - v[k]*w[j]) +
      u[j] * (v[k]*w[i] - v[i]*w[k]) + u[k] * (v[i]*w[j] - v[j]*w[i])
    requireThat([[0,1,2],[0,1,3],[0,2,3],[1,2,3]].some(a => Math.abs(independent(...a)) > 1e-12),
    'Degenerate camera')
    const names = new Set()
    const rows = cuts.map(cut => {
      const { id, axis, at, inside } = cut
      requireThat(label(id) && !names.has(id) && ['u','v'].includes(axis) &&
        Number.isFinite(at) && Number.isFinite(inside) && keys.some(k => k in cut) &&
        Object.keys(cut).every(k => ['id','axis','at','inside'].includes(k) ||
          keys.includes(k) && pair(cut[k]) && (k !== 'width' || cut[k][0] > 0)), 'Invalid photo cut')
      names.add(id)
      return { cut, index: axis === 'u' ? 0 : 1, spans: [] }
    })
    function face(name, vertices) {
      const points = vertices.map(p => {
        const d = dot(w, p)
        const a = dot(u, p) / d, b = dot(v, p) / d
        requireThat(d > 0 && Number.isFinite(a) && Number.isFinite(b), 'Object crosses the camera plane')
        return [a, b]
      })
      // The native writer emits triangles and convex quads.
      const min = [...points[0]], max = [...points[0]]
      for (const p of points) for (let i = 0; i < 2; i++) {
        min[i] = Math.min(min[i], p[i])
        max[i] = Math.max(max[i], p[i])
      }
      for (const { cut: { at }, index: i, spans } of rows) {
        const j = 1 - i
        if (at < min[j] || at >= max[j]) continue
        let lo = Infinity, hi = -Infinity, a = points.at(-1)
        for (const b of points) {
          if ((a[j] <= at) !== (b[j] <= at)) {
            const x = a[i] + (b[i] - a[i]) * ((at - a[j]) / (b[j] - a[j]))
            lo = Math.min(lo, x); hi = Math.max(hi, x)
          }
          a = b
        }
        if (hi > lo) spans.push([lo, hi, name])
      }
    }
    function interval(spans, inside, filter) {
      let low = Infinity, high = -Infinity, low_part, high_part
      for (const [a, b, name] of spans) {
        if (filter && !filter.has(name)) continue
        if (a > high + 1e-7) {
          if (a > inside) break
          low = a
          low_part = name
        }
        if (b > high) {
          high = b
          high_part = name
        }
      }
      if (low < inside && inside < high) return { low, high, low_part, high_part }
    }
    function measure({ cut, spans }) {
      const { id, inside } = cut
      spans.sort((a,b) => a[0] - b[0])
      const span = interval(spans, inside, selected)
      if (!span) return { id, missing: true, fits: null }
      const { low, high, low_part, high_part } = span
      // A different silhouette at this station means the photograph cannot
      // validate the selected edge. This does not infer occlusion by depth.
      const masked = {}
      if (selected) {
        const all = interval(spans, inside)
        if (all.low < low - 1e-7) masked.low = all.low_part
        if (all.high > high + 1e-7) masked.high = all.high_part
      }
      const values = { low, high, width: high - low }
      const errors = {}
      for (const k of keys) if (cut[k]) {
        if (masked[k] || (k === 'width' && (masked.low || masked.high))) continue
        const [a,b] = cut[k], value = values[k]
        errors[k] = round(value - Math.max(a, Math.min(value, b)))
      }
      return { id, low: round(low), high: round(high), width: round(high - low), low_part, high_part, errors,
        ...(selected && { masked }), fits: Object.values(errors).some(x => x !== 0) ? false :
          keys.some(k => cut[k] && !(k in errors)) ? null : true }
    }
    return { face, result: () => ({ id, evidence: 'estimated', cuts: rows.map(measure) }) }
  })
}

async function check([inspection, obj, plans, mode, ...extra]) {
  const topology = plans === '--topology'
  const onlyAssembly = plans === '--assembly' || topology
  const checkpoint = onlyAssembly || mode === '--checkpoint'
  if (onlyAssembly && mode !== undefined) extra.unshift(mode)
  const viewFile = checkpoint && extra.at(-2) === '--views' && extra.pop()
  if (viewFile) extra.pop()
  const photo = mode === '--checkpoint' && extra.length === 2 && extra[0] === '--photo'
  requireThat(plans && (onlyAssembly ? !extra.length && !(topology && viewFile) :
    (mode === undefined || checkpoint) && (!extra.length || photo)),
    'Usage: node check-body.mjs inspect.json body.obj (plan.json [--checkpoint [--photo profile.json] [--views views.json]] | --assembly [--views views.json] | --topology)')
  const frame = viewFile ? read(viewFile) : undefined
  const model = read(inspection)
  const parts = new Map(model.parts.map(p => [p.name, p]))
  const views = viewFile ? projections(frame, parts) : []
  const regions = viewFile ? localVolumes(frame.regions, parts) : []
  const groups = new Map((model.groups ?? []).map(g => [g.name, g]))
  const list = onlyAssembly ? [] : read(plans)
  requireThat(onlyAssembly || Array.isArray(list) && list.length, 'Expected a list of body checks')
  if (photo) {
    // Use a frozen side projection shared by the named bodies. It is never
    // binding metrology and may not replace a measured plan.
    const trace = read(extra[1])
    const { cuts, profile, turns } = trace
    requireThat(trace.version === 1 && trace.op === 'profile' && trace.status === 'review' &&
      trace.evidence === 'estimated' && Array.isArray(cuts) && cuts.every(Number.isFinite) &&
      Array.isArray(profile) && profile.filter(row => row?.some(Number.isFinite)).length >= 3 &&
      Array.isArray(turns), 'Need a usable photo profile with at least three visible cuts')
    for (const plan of list) {
      requireThat(plan.datum && (plan.evidence ?? 'estimated') === 'estimated' &&
        !['cuts', 'profile', 'turns'].some(key => key in plan),
      'With --photo supply a datum and omit cuts, profile and turns. Keep measured checks separate.')
      Object.assign(plan, { cuts, profile, turns })
    }
  }
  if (checkpoint) {
    // Report the complete set of stale keys before a scan. Show real
    // instance paths but never silently substitute another solid.
    const requested = list.flatMap(p => [p?.datum?.name, ...(Array.isArray(p?.names) ? p.names : [])])
    const missing = [...new Set(requested.filter(k => typeof k === 'string' && !parts.has(k)))]
    if (missing.length) {
      const leaves = new Set(missing.map(k => k.split('.').at(-1)))
      const choices = [...parts.keys()].filter(k => leaves.has(k.split('.').at(-1)))
      const hint = choices.length ? '. Matching part paths: ' + choices.slice(0, 12).join(', ') : ''
      throw Error('Missing inspect part(s): ' + missing.join(', ') + hint + '. Check names and datum against inspect.')
    }
  }
  const checks = list.map(plan => prepare(plan, parts, groups, checkpoint))
  // One coarse XY footprint finds conflicts outside the planned cuts.
  // Reuse the two OBJ passes and keep finer, part-local samples separate.
  const assembly = checkpoint && !topology ? occupancy(parts.keys(), 0, 2, [], 240) : null
  const missing = new Set(checkpoint ? parts.keys() :
    checks.flatMap(c => c.datum ? [...c.names, c.datum.name] : c.names))
  const bounds = new Map()
  let active = [], anchors = [], name, box
  // Count neighbours once per OBJ index, within one part. Do not weld seams,
  // count shared edges twice or introduce diagonals into the exported polygons.
  // Reuse the two assembly passes. Store rim links only for likely fans.
  const candidates = new Map(), planarFans = []
  function finishPart(vertices) {
    for (const v of vertices) {
      if (v.triangles >= 12) candidates.set(v.id, v.triangles)
      if (!v.neighbours) continue
      const degree = v.neighbours.size
      for (const { mesh, vertex } of active) {
        if (vertex) vertex(name, v)
        if (degree >= 12) mesh.crowded++
        if (degree > mesh.peak) Object.assign(mesh, { peak: degree, part: name, point_mm: v.map(round) })
      }
    }
  }
  await walk(obj, part => {
    name = part
    active = checks.filter(c => c.names.includes(name))
    anchors = checks.filter(c => c.datum?.name === name)
    if (checkpoint) {
      requireThat(parts.has(name) && !bounds.has(name), 'Unexpected or repeated OBJ part ' + name)
      box = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity]
      bounds.set(name, box)
    }
    return checkpoint || active.length || anchors.length
  }, (name, face) => {
    for (const view of views) view.face(name, face)
    missing.delete(name)
    let u = face.at(-1)
    for (const v of face) {
      if (active.length) {
        if (!u.neighbours) u.neighbours = new Set()
        if (!v.neighbours) v.neighbours = new Set()
        u.neighbours.add(v)
        v.neighbours.add(u)
      }
      if (checkpoint && v.triangles !== null) {
        // A quad or larger face disqualifies a triangle fan at this point.
        v.triangles = face.length === 3 ? (v.triangles ?? 0) + 1 : null
      }
      if (assembly) {
        assembly.bound(v)
        for (let i = 0; i < 3; i++) {
          box[i] = Math.min(box[i], v[i])
          box[i + 3] = Math.max(box[i + 3], v[i])
        }
      }
      for (const c of anchors) c.sample(v)
      for (const c of active) c.edge(u, v)
      u = v
    }
  }, finishPart)
  requireThat(!missing.size, 'Missing OBJ faces for ' + [...missing].join(', '))
  const scans = checks.map(c => c.scan).filter(Boolean)
  requireThat(scans.length <= 8, 'Check up to eight volumes at once')
  if (assembly) scans.push(assembly, ...regions)
  if (scans.length || candidates.size) {
    for (const scan of scans) scan.start()
    await walk(obj, () => true, (name, face) => {
      for (const scan of scans) scan.face(name, face)
      if (candidates.size && face.length === 3) {
        for (let i = 0; i < 3; i++) {
          const v = face[i]
          if (candidates.has(v.id)) (v.rim ??= new Map()).set(face[(i + 1) % 3], face[(i + 2) % 3])
        }
      }
    }, (vertices, part) => {
      if (!candidates.size) return
      for (const v of vertices) {
        if (v.rim && flatFan(v, candidates.get(v.id))) {
          planarFans.push({ part, point_mm: v.map(round), spokes: v.rim.size })
        }
      }
    })
  }
  const results = checks.map(c => c.result())
  let output = topology ? { planar_fans: planarFans } : results
  if (assembly) {
    // A sample can graze both sides of an exactly shared plane.
    // Its long depth interval still encloses no common volume.
    const whole = assembly.result([])
    for (const scan of [whole, ...results.map(r => r.occupancy).filter(Boolean)]) {
      scan.overlaps = scan.overlaps.filter(({ parts: [a, b] }) => {
        const p = bounds.get(a), q = bounds.get(b)
        return [0, 1, 2].every(i => Math.min(p[i + 3], q[i + 3]) - Math.max(p[i], q[i]) > 1e-7)
      })
    }
    output = { closures: closures(results), planar_fans: planarFans, assembly: whole, checks: results }
    if (regions.length) output.regions = regions.map(r => r.read())
    if (views.length) output.views = views.map(v => v.result())
    if (photo) output.profile_misses = results.flatMap(r => r.sections
      .filter(s => s.profile_fits === false || s.turn_fits === false)
      .map(s => ({ parts: r.names, at: s.at, near_error_mm: s.near_error_mm,
        far_error_mm: s.far_error_mm, bend_miss: s.turn_fits === false })))
  }
  console.log(JSON.stringify(output, null, 2))
  if (results.some(r => r.decision === 'reject')) process.exitCode = 1
}
check(process.argv.slice(2)).catch(e => { console.error(e.message); process.exitCode = 2 })
