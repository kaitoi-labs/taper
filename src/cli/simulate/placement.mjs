// The marker is a fixed scene datum, in mm. The tracked point is the center
// of one payload collider. Every collider on the payload gets a gap check.
export class Placement {
  constructor(sim, grip, spec) {
    this.spec = spec
    this.grip = grip
    this.part = sim.geoms.indexOf('collision:'+spec.part)
    this.support = sim.geoms.indexOf('collision:'+spec.support)
    const m = sim.model
    const load = [], arm = []
    const links = new Set(sim.joints.map(j => j.body))
    const bodies = m.geom_bodyid, radius = m.geom_rbound
    sim.geoms.forEach((name, id) => {
      if (!name.startsWith('collision:')) return
      if (bodies[id] === grip.body) load.push(id)
      if (links.has(bodies[id])) arm.push(id)
    })
    if (!load.includes(this.part) || this.support < 0 || !arm.length)
      throw Error('Unknown placement collider.')
    this.pairs = arm.flatMap(a => load.map(b => ({a, b, radius:radius[a]+radius[b]})))
    this.minimum = Infinity
  }

  position({data:d}) {
    const xyz = d.geom_xpos, i = this.part*3, [x,y] = this.spec.xy
    this.error = Math.hypot(xyz[i]*1000-x, xyz[i+1]*1000-y)
    return this.error <= this.spec.within
  }

  // Check once at verified release, then on every solver step during return.
  // Bounding spheres only reject pairs that cannot improve the running minimum.
  clearance({mj, model, data, geoms}) {
    const xyz = data.geom_xpos
    for (const {a,b,radius} of this.pairs) {
      const i = 3*a, j = 3*b
      const squared = (xyz[i]-xyz[j])**2+(xyz[i+1]-xyz[j+1])**2+(xyz[i+2]-xyz[j+2])**2
      if (squared >= (radius+this.minimum*.001)**2) continue
      const gap = mj.mj_geomDistance(model, data, a, b, Math.sqrt(squared)+radius, null)*1000
      if (!Number.isFinite(gap)) return 'Clearance unavailable'
      if (gap < this.minimum) {
        this.minimum = gap
        this.closest = geoms[a].slice('collision:'.length)
      }
    }
    if (this.minimum < this.spec.clear) return 'Clearance lost · '+this.closest
  }
}
