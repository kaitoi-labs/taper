// Compile once per engine. A fresh instance isolates each result and any traps.
export async function createEngine(bytes) {
  if (bytes === undefined) {
    const url = new URL('./engine.wasm', import.meta.url)
    if (url.protocol === 'file:') {
      bytes = await (await import('node:fs/promises')).readFile(url)
    } else {
      const response = await fetch(url)
      if (!response.ok) throw Error(`Cannot load engine (${response.status})`)
      bytes = await response.arrayBuffer()
    }
  }
  const module = await WebAssembly.compile(bytes)
  return function build(source, { chord = 'auto', layout = 'assembly', stepLayout = 'auto', view = 'iso' } = {}) {
    if (typeof source !== 'string') throw TypeError('Expected a script string')
    const input = new TextEncoder().encode(source)
    if (!input.length || input.length > 262144) throw RangeError('Expected 1–262144 UTF-8 bytes')
    if (chord !== 'auto' && (!Number.isInteger(chord) || chord < 1 || chord > 1000))
      throw RangeError('Expected auto or 1–1000 micrometres')
    const mode = ['compact', 'shared', 'rings', 'assembly'].indexOf(layout)
    const step = ['auto', 'separate', 'grouped'].indexOf(stepLayout)
    if (step < 0) throw RangeError('Unknown STEP layout')
    const camera = ['iso', 'front', 'back', 'left', 'right', 'top'].indexOf(view)
    if (mode < 0 || camera < 0) throw RangeError('Unknown layout or view')
    const api = new WebAssembly.Instance(module, {}).exports
    const ptr = api.input(input.length)
    if (!ptr) throw Error('Cannot reserve input')
    new Uint8Array(api.memory.buffer, ptr, input.length).set(input)
    const status = api.run(chord === 'auto' ? 0xffffffff : chord, mode | (step << 8), camera)
    function result(i) {
      const start = api.result_ptr(i), size = api.result_len(i)
      if (!start || !size) throw Error('Missing result')
      return new Uint8Array(api.memory.buffer, start, size).slice()
    }
    const message = new TextDecoder().decode(result(0))
    if (status) throw Error(message)
    return { message, glb: result(1), step: result(2), stl: result(3), ppm: result(4) }
  }
}
