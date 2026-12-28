export interface MechanismOptions {
  /** Mesh chord in whole micrometres, 1–100. Defaults to 5. */
  chord?: number
  /** Original version 1 JSON text. Omit for scripts with an inline block. */
  companion?: string
}
export type Vector3 = [number, number, number]
export interface MassProperties {
  mass_kg: number
  center_mm: Vector3
  /** World coordinates, about this body's center of mass. */
  inertia_kg_m2: [Vector3, Vector3, Vector3]
}
/** Local shape in a world frame. Cylinder size is diameter, diameter, full length along local Z. */
export interface Collider {
  part: string
  shape: 'local_bounds' | 'cylinder'
  center_mm: Vector3
  axes: [Vector3, Vector3, Vector3]
  size_mm: Vector3
}
export interface Contacts {
  boxes: Collider[]
  cylinders?: Collider[]
}
export interface Body {
  name: string
  rest: MassProperties
  excluded: string[]
  solids: unknown[]
}
export interface Station extends Partial<Contacts> {
  q: number
  site_mm: Vector3
  normal: Vector3
  axes: [Vector3, Vector3, Vector3]
  moving?: MassProperties
  load?: { gravity_force_N: number } | { axis_inertia_kg_m2: number, gravity_torque_Nm: number }
}
export interface SingleInspection {
  clearance?: AssemblyInspection['clearance']
  version: 1
  design: string
  passed: boolean
  scope: 'declared checks only'
  joint: string
  group: string
  members: string[]
  driver: string
  stop: string
  max: number
  unit: 'deg' | 'mm'
  axis: Vector3
  pivot_mm: Vector3
  poses: Record<string, number>
  samples: Station[]
  additional_states?: Station[]
  default: Station
  chord_um: number
  parts: number
  evaluated_poses: number
  meshed_parts: number
  site: string
  target: string
  frame: string
  binding: { kind: 'hinge' | 'slide' } & Record<string, unknown>
  physics: {
    basis: string
    gravity_m_s2: Vector3
    input: Record<string, unknown>
    fixed: Body & Contacts
    moving: Body
  } | null
  travel: Record<string, unknown> | null
  grasp: Record<string, unknown> | null
}
/** Parallel arrays follow declaration order. Match simulator coordinates by joint name. */
export interface AssemblyInspection {
  version: 2
  design: string
  mechanism: string
  passed: boolean
  scope: 'sampled rigid motion and declared properties only'
    | 'sampled rigid motion, declared properties and specified box sweeps only'
    | 'sampled rigid motion, declared properties and specified collider sweeps only'
  /** Present only for declared motions. Each span uses normalized segment progress. */
  clearance?: {
    interpolation: 'linear in joint coordinates'
    domain: [0, 1]
    unboxed_parts: string[]
    allowed_contacts: [string, string][]
    segments: {
      from: string
      to: string
      state: 'clear' | 'blocked' | 'unresolved'
      pairs: number
      queries: number
      /** First contact required at closure. The bounds describe separation, never penetration depth. */
      contacts?: {
        parts: [string, string]
        outcome: 'reached' | 'missed' | 'interference' | 'unresolved'
        end_gap_bounds_mm: [number, number] | null
      }[]
      /** Bounds on the smallest collider distance along this motion. Null between means all checked pairs. */
      minimum?: {
        required_mm: number
        state: 'clear' | 'blocked' | 'unresolved'
        /** Conservative progress range containing all possible minima, including ties. */
        progress: [number, number]
        between: [string, string] | null
        lower_mm: number
        upper_mm: number | null
        converged: boolean
        witness: { parts: [string, string], fraction: number } | null
      }
      issues: {
        parts: [string, string]
        exhausted: boolean
        spans: { lo: number, hi: number, state: 'clear' | 'blocked' | 'unresolved' }[]
      }[]
    }[]
  }
  joints: {
    binding: {
      name: string
      group: string
      kind: 'hinge' | 'slide'
      driver: string
      stop: string
      site: { name: string, part: string, offset_mm: Vector3, normal_axis: string }
    } & Record<string, unknown>
    parent: string | null
    members: string[]
    max: number
    unit: 'deg' | 'mm'
  }[]
  default: number[]
  poses: Record<string, number[]>
  samples: {
    q: number[]
    sites: {
      site_mm: Vector3
      normal: Vector3
      axis: Vector3
      pivot_mm: Vector3
      bearing_error_mm: number
    }[]
    max_position_error_mm: number
  }[]
  frame: string
  chord_um: number
  parts: number
  evaluated_poses: number
  meshed_parts: number
  physics: {
    bodies: (Body & Contacts & { group: string | null })[]
    gravity_m_s2: Vector3
    coverage: string
    friction: Record<string, unknown>
    links: { group: string, moving: Record<string, unknown>, damping: Record<string, unknown> }[]
    base: Record<string, unknown>
  } | null
}
export type Inspection = SingleInspection | AssemblyInspection
export type GeometryOnly = { status: 'geometry_only', mechanism: null }
export interface Mechanism {
  /** The original Rust JSON and CLI status, without reformatting numbers. */
  inspectRaw(source: string, options?: MechanismOptions): { text: string, status: 0 | 2 }
  /** A failed check returns diagnostics. Malformed input throws. */
  inspect(source: string, options?: MechanismOptions): Inspection | GeometryOnly
  /** Return a revised script. Throws if checks fail or the pose is unknown. */
  pose(source: string, name: string, options?: MechanismOptions): string
  /** Return MJCF XML in SI units. Requires a passing inspection and physics. */
  mjcf(source: string, options?: MechanismOptions): string
}
/** Compile the optional module once. Each call uses isolated memory. */
export function createMechanism(bytes?: ArrayBuffer | Uint8Array): Promise<Mechanism>
