import { Sequence } from './monitor.mjs'

// This adapter consumes only the engine's checked MJCF. No script parsing here.
const vec = (array, index, width = 3) => array.slice(index * width, (index + 1) * width)
const axis = [0, 1, 2]
const clamp = (x, lo, hi) => Math.min(Math.max(x, lo), hi)

export class Simulation {
  constructor(mj, xml) {
    this.mj = mj
    const m = this.model = mj.MjModel.from_xml_string(xml)
    const d = this.data = new mj.MjData(m)
    const opt = m.opt
    this.dt = opt.timestep
    this.gravity = opt.gravity.slice()
    opt.delete()
    this.dragJac = new mj.DoubleBuffer(3 * m.nv)
    this.damping = m.dof_damping.slice()
    this.friction = m.geom_friction.slice()
    const names = m.names
    const name = start => new TextDecoder().decode(names.subarray(start, names.indexOf(0, start)))
    this.name = name(0)
    this.bodies = Array.from(m.name_bodyadr, name)
    this.geoms = Array.from(m.name_geomadr, name)
    this.loose = []
    this.joints = []
    m.name_jntadr.forEach((addr, i) => {
      const body = m.jnt_bodyid[i], q = m.jnt_qposadr[i]
      if (m.jnt_type[i] === mj.mjtJoint.mjJNT_FREE.value) {
        this.loose.push({body, q, name:this.bodies[body]})
        return
      }
      const hinge = m.jnt_type[i] === mj.mjtJoint.mjJNT_HINGE.value
      if ((!hinge && m.jnt_type[i] !== mj.mjtJoint.mjJNT_SLIDE.value) || !m.jnt_limited[i])
        throw Error('Expected a limited hinge or slide.')
      const scale = hinge ? 180 / Math.PI : 1000
      const [lo, hi] = vec(m.jnt_range, i, 2)
      this.joints.push({ i, body, q, name:name(addr), hinge,
        lo:lo * scale, hi:hi * scale, scale, unit:hinge ? '°' : 'mm' })
    })
    this.motors = Array.from({length:m.nu}, (_,i) => {
      const joint = this.joints.find(j => j.i === m.actuator_trnid[2*i])
      if (!joint) throw Error('Motor needs a hinge or slide.')
      return {i, joint, limit:m.actuator_forcerange[2*i+1], unit:joint.hinge ? 'N·m' : 'N'}
    })
    this.poses = Array.from(m.name_keyadr, (addr,i) =>
      ({name:name(addr), q:vec(m.key_qpos, i, m.nq)}))
    const seq = m.name_textadr.findIndex(addr => name(addr) === 'sequences')
    this.sequences = new Map()
    if (seq >= 0) {
      const start = m.text_adr[seq], data = m.text_data
      const json = new TextDecoder().decode(data.subarray(start, data.indexOf(0,start)))
      this.sequences = new Map(Object.entries(JSON.parse(json)))
    }
    this.home = m.qpos0.slice()
    this.reset()
  }

  dispose() {
    this.dragJac.delete()
    this.data.delete()
    this.model.delete()
  }

  reset(q = this.home) {
    const { mj, model:m, data:d } = this
    this.sequence = null
    this.placement = null
    mj.mj_resetData(m, d)
    d.qpos.set(q)
    this.drive(q)
    mj.mj_forward(m, d)
    this.remainder = 0
    this.force = 0
  }

  // Setting a pose is an initial condition. Running the simulation never writes positions.
  pose(joint, value) {
    if (!Number.isFinite(value)) return
    const q = this.data.qpos.slice()
    q[joint.q] = clamp(value, joint.lo, joint.hi) / joint.scale
    this.reset(q)
  }

  // Running commands change targets only. Contacts can stop a joint short.
  start(name) {
    const steps = this.sequences.get(name)
    if (!steps) throw Error('Unknown sequence')
    this.sequence = new Sequence(this, name, steps)
  }

  target({i,joint:j}, value) {
    this.sequence = null
    if (Number.isFinite(value)) this.data.ctrl[i] = clamp(value,j.lo,j.hi) / j.scale
  }

  drive(q, sequence = null) {
    for (const motor of this.motors) this.target(motor,q[motor.joint.q]*motor.joint.scale)
    this.sequence = sequence
  }

  settings(g, damping, friction) {
    const { model:m } = this
    const opt = m.opt
    opt.gravity.set(this.gravity.map(v => v * g))
    opt.delete()
    m.dof_damping.set(this.damping.map(v => v * damping))
    m.geom_friction.set(this.friction.map((v, i) => i % 3 === 0 ? v * friction : v))
    this.mj.mj_forward(m, this.data)
  }

  movable(body) {
    return this.model.body_weldid[body] !== 0
  }

  // Point and force are in the world frame. Save the picked point in body coordinates.
  point({ body, local }) {
    const { xpos, xmat } = this.data
    return axis.map(r => {
      const a = body * 9 + 3 * r
      return xpos[3 * body + r] + xmat[a] * local[0] + xmat[a+1] * local[1] + xmat[a+2] * local[2]
    })
  }

  pull(grab) {
    const { mj, model:m, data:d, dragJac, dt } = this
    const p = this.point(grab)
    mj.mj_jac(m, d, dragJac, null, p, grab.body)
    const J = dragJac.GetView(), velocity = [0,0,0]
    const v = d.qvel, inv = m.dof_invweight0
    // Approximate effective inverse mass scales the spring for small and large parts.
    let inverse = 0
    for (let i=0; i<J.length; i++) {
      velocity[Math.floor(i/m.nv)] += J[i] * v[i % m.nv]
      inverse += J[i] ** 2 * inv[i % m.nv]
    }
    if (!(inverse > 1e-10)) return
    const omega = Math.min(74, .15 / dt)
    const mass = Math.min(1 / inverse, m.body_subtreemass[grab.body] * 4)
    const force = axis.map(i => mass * omega * (omega * (grab.goal[i] - p[i]) - 1.65 * velocity[i]))
    const length = Math.hypot(...force)
    const gain = Math.min(1, 110 * mass / (length || 1))
    this.force = length * gain
    const applied = d.qfrc_applied
    for (let i=0; i<m.nv; i++)
      applied[i] = gain * (J[i]*force[0] + J[m.nv+i]*force[1] + J[2*m.nv+i]*force[2])
  }

  advance(seconds, grab = null) {
    const { mj, model:m, data:d, dt } = this
    this.remainder += clamp(seconds, 0, .05)
    const count = Math.floor(this.remainder/dt + 1e-8)
    this.remainder -= count * dt
    this.force = 0
    const pulling = grab && this.movable(grab.body)
    const run = this.sequence
    let stopped = false
    for (let i=0; i<count; i++) {
      if (pulling) this.pull(grab)
      mj.mj_step(m, d)
      if (run?.active && run.tick()) {
        this.remainder = 0
        stopped = true
        break
      }
    }
    if (pulling) d.qfrc_applied.fill(0)
    mj.mj_forward(m, d)
    return stopped
  }
}
