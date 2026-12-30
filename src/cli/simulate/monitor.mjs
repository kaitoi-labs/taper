import { Placement } from './placement.mjs'

// The exported model uses elliptic contacts. The first force row is the
// normal load. Orient both normals toward the same free body before comparing.
function contacts({data:d, model:m}, grip, placement) {
  const forces = d.efc_force, bodies = m.geom_bodyid
  const loads = [[0,0,0],[0,0,0]]
  let supported = false, onTarget = false, other = false
  const list = d.contact
  try {
    for (let i=0; i<list.size(); i++) {
      const c = list.get(i)
      try {
        const row = c.efc_address
        if (row < 0 || !(forces[row] > 1e-6)) continue
        const [a,b] = c.geom
        const sign = bodies[a] === grip.body ? -1 : bodies[b] === grip.body ? 1 : 0
        if (!sign) continue
        const id = sign < 0 ? b : a
        const pad = grip.pads.indexOf(id)
        const normal = c.frame
        if (pad < 0) {
          supported = true
          if (placement) {
            if (id !== placement.support) other = true
            else if ((sign < 0 ? a : b) === placement.part && sign*normal[2] > .5) onTarget = true
          }
          continue
        }
        for (let k=0; k<3; k++) loads[pad][k] += sign * forces[row] * normal[k]
      } finally { c.delete() }
    }
  } finally { list.delete() }
  const [a,b] = loads
  const force = loads.map(v => Math.hypot(...v))
  const opposed = force.every(f => f > 1e-6) &&
    a[0]*b[0]+a[1]*b[1]+a[2]*b[2] < -.5 * force[0] * force[1]
  return {force, opposed, supported, seated:onTarget && !other && force.every(f => f < 1e-6)}
}

// Express the payload center in each pad's frame. Rotation of the whole
// assembly must not be counted as slip.
function offsets({xipos, xpos, xmat}, grip) {
  return grip.links.map(link => {
    const xyz = [0,1,2].map(k => (xipos[3*grip.body+k] - xpos[3*link+k])*1000)
    return [0,1,2].map(k => xyz.reduce((n,v,r) => n + v*xmat[9*link+3*r+k], 0))
  })
}

// Relative orientation is transpose(pad) * load. The trace of its change
// gives the shortest turn about any axis, including a spin in place.
function orientations({xmat}, grip) {
  return grip.links.map(link => {
    const out = new Float64Array(9)
    for (let i=0; i<3; i++) for (let j=0; j<3; j++) for (let k=0; k<3; k++)
      out[3*i+j] += xmat[9*link+3*k+i] * xmat[9*grip.body+3*k+j]
    return out
  })
}

function rotation(data, grip) {
  return Math.max(...orientations(data, grip).map((r,i) => {
    const trace = r.reduce((sum,v,j) => sum+v*grip.frames[i][j], 0)
    return Math.acos(Math.max(-1, Math.min(1, (trace-1)/2))) * 180/Math.PI
  }))
}

class Monitor {
  constructor(sim) {
    this.sim = sim
    this.stuck = sim.motors.map(() => 0)
  }

  begin(step) {
    this.step = step
    this.stuck.fill(0)
    this.stable = 0
    this.pending = step.place && new Placement(this.sim, this.grip, step.place)
    if (step.action !== 'grip') return
    this.sim.placement = null
    const {loose, geoms, model} = this.sim
    const pads = step.pads.map(p => geoms.indexOf('collision:'+p))
    const body = loose.find(b => b.name === step.load)?.body
    if (!body || pads.includes(-1)) throw Error('Unknown load or pad in grip.')
    this.grip = {body, pads, links:pads.map(p => model.geom_bodyid[p]), limit:step.drift, rotation:step.rotation}
    this.rotation = this.drift = this.rise = this.lost = 0
  }

  // Called on a physics clock, independent of browser frame rate.
  sample(ms) {
    const {data:d, model:m, motors} = this.sim
    const {step, grip, pending} = this
    const guard = this.sim.placement
    if (guard && !contacts(this.sim, guard.grip, guard).seated) return 'Support lost'
    if (grip) {
      const state = this.contact = contacts(this.sim, grip, pending)
      const z = d.xipos[3*grip.body+2]*1000
      if (grip.origin && step.action !== 'release') {
        this.rise = z - grip.z
        const now = offsets(d, grip)
        this.drift = Math.max(...now.map((p,i) => Math.hypot(...p.map((x,j) => x-grip.origin[i][j]))))
        this.lost = state.opposed ? 0 : this.lost + ms
        if (this.drift > grip.limit || this.lost >= 16) return 'Slip or contact loss'
        if (grip.frames) {
          this.rotation = rotation(d, grip)
          if (!(this.rotation <= grip.rotation)) return 'Rotational slip'
        }
      }
      const ok = pending ? pending.position(this.sim) && state.seated
        : step.action === 'release' ? state.supported && state.force.every(f => f < 1e-6)
        : state.opposed && (step.action !== 'lift' || (!state.supported && this.rise >= step.height))
      this.stable = ok ? this.stable+ms : 0
    }
    for (const {i,joint:j,limit} of motors) {
      const pad = grip?.links.indexOf(j.body) ?? -1
      // Only a loaded closing pad may deliberately stop short of its target.
      if (pad >= 0 && step.action !== 'release' && this.contact.force[pad] > 1e-6) { this.stuck[i] = 0; continue }
      const error = Math.abs(d.ctrl[i]-d.qpos[j.q])*j.scale
      const speed = Math.abs(d.qvel[m.jnt_dofadr[j.i]])*j.scale
      const stalled = error > (j.hinge ? 1 : .2) && speed < (j.hinge ? 1 : .5) &&
        Math.abs(d.actuator_force[i]) >= .99*limit
      this.stuck[i] = stalled ? this.stuck[i]+ms : 0
      if (this.stuck[i] >= 100) return 'Motor stall · '+j.name
    }
  }

  finish() {
    const {step, grip, sim} = this
    if (this.pending && this.stable < 40) {
      if (!this.contact.seated) return 'Support not verified · '+this.pending.spec.support
      if (this.pending.error > this.pending.spec.within) return 'Off target · '+this.pending.spec.marker
      return 'Placement not stable'
    }
    if (step.action !== 'move' && this.stable < 40)
      return {grip:'No opposing grip', lift:'Lift not verified', release:'Release not verified'}[step.action]
    for (const {i,joint:j} of sim.motors) {
      if (step.action !== 'release' && grip?.links.includes(j.body)) continue
      if (Math.abs(sim.data.ctrl[i]-sim.data.qpos[j.q])*j.scale > (j.hinge ? 1 : .2))
        return 'Target missed · '+j.name
    }
    if (step.action === 'grip') {
      grip.origin = offsets(sim.data, grip)
      if (grip.rotation) grip.frames = orientations(sim.data, grip)
      grip.z = sim.data.xipos[3*grip.body+2]*1000
    }
    if (step.action === 'release') {
      this.grip = this.contact = null
      if (this.pending) {
        const failure = this.pending.clearance(sim)
        if (failure) return failure
        sim.placement = this.pending
      }
    }
  }
}

// A sequence only changes controls. Pausing never resets a loose body.
export class Sequence extends Monitor {
  constructor(sim, name, steps) {
    super(sim)
    this.name = name
    this.steps = steps
    this.index = 0
    this.active = true
    this.startStep()
  }

  startStep() {
    const step = this.steps[this.index]
    const {sim} = this
    this.begin(step)
    this.ticks = this.last = 0
    this.interval = Math.max(1, Math.round(.004/sim.dt))
    this.end = Math.round(.001*step.ms/sim.dt)
    sim.drive(sim.poses.find(p => p.name === step.pose).q, this)
  }

  tick() {
    const guard = this.sim.placement
    if (guard) {
      this.failure = guard.clearance(this.sim)
      if (!this.failure && !guard.position(this.sim)) this.failure = 'Load moved off target'
      if (this.failure) { this.active = false; return true }
    }
    if (++this.ticks < this.end && this.ticks % this.interval) return false
    const ms = Math.round(1000*(this.ticks-this.last)*this.sim.dt)
    this.last = this.ticks
    this.failure = this.sample(ms)
    if (!this.failure && this.ticks < this.end) return false
    this.failure ||= this.finish()
    if (!this.failure && this.index+1 < this.steps.length) {
      this.index++
      this.startStep()
      return false
    }
    this.active = false
    return true
  }
}
