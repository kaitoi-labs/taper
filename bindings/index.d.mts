export interface Options {
  /** Target in whole micrometres from 1 to 1000. Defaults to auto. */
  chord?: number | 'auto'
  /** Optional UV atlas side in texels. Power of two from 256 to 16384. */
  atlas?: number
  layout?: 'compact' | 'shared' | 'rings' | 'assembly' | 'lightweight'
  /** Defaults to auto, independently of mesh quality. */
  stepLayout?: 'auto' | 'separate' | 'grouped'
  view?: 'iso' | 'front' | 'back' | 'left' | 'right' | 'top'
}
export interface Delivery {
  message: string
  glb: Uint8Array
  step: Uint8Array
  stl: Uint8Array
  ppm: Uint8Array
}
export interface CheckOptions {
  set?: string[]
  expect?: string[]
  /** Baseline script text, independent of the proposed edits. */
  against?: string
  /** Rules text. */
  checks?: string
}
export interface CheckResult {
  ok: boolean
  parts: number
  changes: string[]
  missing: string[]
  unexpected: string[]
}
export type DisplayOptions = Pick<Options, 'chord' | 'layout' | 'atlas'>
export interface Display {
  /** Only the display mesh. Does not test CAD or manufacturing delivery. */
  display(source: string, options?: DisplayOptions): Pick<Delivery, 'message' | 'glb'>
  /** In-memory glTF descriptors and the single transferable buffer they reference. */
  geometry(source: string, options?: DisplayOptions): {
    message: string
    document: Record<string, unknown>
    buffer: ArrayBuffer
  }
}
export interface EditSession extends Display {
  (source: string, options?: Options): Delivery
  /** Release the instance and its cached geometry. The next edit starts fresh. */
  clear(): void
}
export interface Build extends Display {
  /** Dimension and angle declarations in source order. Does not validate the solids. */
  params(source: string): Array<{
    name: string, kind: 'param' | 'length', line: number,
    expression: string, value: number, unit: 'mm' | 'deg'
  }>
  /** Rewrite named settings with the engine's statement editor. Build to validate geometry. */
  edit(source: string, set: string[]): string
  /** Display only. sizeMm reports sampled world extents, unsuitable for checking fit. */
  preview(source: string, options?: { width?: number, height?: number, view?: Options['view'] }): {
    design: string
    parts: number
    sizeMm: [number, number, number]
    ppm: Uint8Array
  }
  /** PNG images from one sampled model. Defaults to iso, front and top. */
  views(source: string, selected?: ReadonlyArray<NonNullable<Options['view']>>): Partial<Record<NonNullable<Options['view']>, Uint8Array>>
  /** Views of unfinished work. Uses the largest rounding that fits, or opens a bend, where the authored one cannot be built. */
  draft(source: string, selected?: ReadonlyArray<NonNullable<Options['view']>>): {
    images: Partial<Record<NonNullable<Options['view']>, Uint8Array>>
    /** One line for each size that was changed. Empty when the script builds as written. */
    draft: string[]
  }
  /** Create an isolated edit session for successive versions of one design. */
  session(): EditSession
  (source: string, options?: Options): Delivery
  check(source: string, options?: CheckOptions): CheckResult
  /** Candidate clearance assertions for the selected geometry. Review before use. */
  seats(source: string, options?: Pick<CheckOptions, 'set'>): string
  inspect(source: string, options?: Pick<CheckOptions, 'set'> & { draft?: false }): Inspection
  /** Inspect unfinished work and list each changed size in the draft field. */
  inspect(source: string, options: Pick<CheckOptions, 'set'> & { draft: boolean }): SceneReport & {
    /** Null when the script without `set` has no draft to compare. */
    changes: Inspection['changes'] | null
  }
}
export interface SceneReport {
  design: string
  parts: Record<string, unknown>[]
  groups: Record<string, unknown>[]
  [field: string]: unknown
}
export interface Inspection extends SceneReport {
  changes: Record<string, string[]>
}
export function createEngine(bytes?: ArrayBuffer | Uint8Array): Promise<Build>
