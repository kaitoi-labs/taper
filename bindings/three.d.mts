import { Loader, Group, Mesh } from 'three'
import type { DisplayOptions } from './index.mjs'

export interface Model extends Group {
  /** Editable source of the last successful build. */
  readonly source: string
  getPart(path: string): Mesh | undefined
  /** Include units with length values, e.g. { knob: '20mm' }. */
  setParameters(values: Record<string, string | number>): Promise<this>
  /** Terminate the worker and release the model's GPU resources. */
  dispose(): void
}
export class ModelLoader extends Loader<Model> {
  options: DisplayOptions & { direct?: boolean }
  parseAsync(source: string): Promise<Model>
}
