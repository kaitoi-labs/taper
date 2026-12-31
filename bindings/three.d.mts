import { Loader, Group, Mesh } from 'three'
import type { Build, DisplayOptions, Inspection } from './index.mjs'

export interface Model extends Group {
  /** Editable source of the last successful build. */
  readonly source: string
  getPart(path: string): Mesh | undefined
  /** Display new script text in this group. Failure preserves the last valid scene. */
  setSource(source: string): Promise<this>
  /** List source declarations, including computed lengths. */
  getParameters(): Promise<ReturnType<Build['params']>>
  /** Inspect a proposed edit without changing the displayed model or source. */
  getChanges(values: Record<string, string | number>): Promise<Inspection['changes']>
  /** Include units with length values, e.g. { knob: '20mm' }. */
  setParameters(values: Record<string, string | number>): Promise<this>
  /** Terminate the worker and release the model's GPU resources. */
  dispose(): void
}
export class ModelLoader extends Loader<Model> {
  options: DisplayOptions & { direct?: boolean }
  parseAsync(source: string): Promise<Model>
}
