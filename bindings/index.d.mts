export interface Options {
  /** Target in whole micrometres from 1 to 1000. Defaults to auto. */
  chord?: number | 'auto'
  layout?: 'compact' | 'shared' | 'rings' | 'assembly'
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
export type Build = (source: string, options?: Options) => Delivery
export function createEngine(bytes?: ArrayBuffer | Uint8Array): Promise<Build>
