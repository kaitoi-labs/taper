// Ordinary calls are isolated. Each opt-in edit session owns a separate instance.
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
  function analyze(mode, source, { set = [], expect = [], against, checks } = {}) {
    const values = [source, against ?? '', checks ?? '']
    if (!source || against === '' || checks === '') throw TypeError('Empty script or checks')
    for (const [flag, entries] of [['--set', set], ['--expect', expect]]) {
      if (!Array.isArray(entries)) throw TypeError('Expected an array for ' + flag)
      for (const entry of entries) values.push(flag, entry)
    }
    if (values.some(s => typeof s !== 'string' || s.includes('\0'))) throw TypeError('Expected NUL-free strings')
    const api = new WebAssembly.Instance(module, {}).exports
    const input = new TextEncoder().encode(values.join('\0'))
    const ptr = api.request(input.length)
    if (!ptr) throw RangeError('Report request exceeds 1 MiB')
    new Uint8Array(api.memory.buffer, ptr, input.length).set(input)
    const status = api.analyze(mode)
    const text = new TextDecoder().decode(new Uint8Array(api.memory.buffer, api.result_ptr(0), api.result_len(0)))
    if (status) throw Error(text)
    return JSON.parse(text)
  }
  function session() {
    let api
    function clear() { api = undefined }
    function edit(source, options) {
      try {
        api ??= new WebAssembly.Instance(module, {}).exports
        return deliver(source, options, api)
      } catch (error) {
        clear()
        throw error
      }
    }
    return Object.assign(edit, { clear })
  }
  return Object.assign(build, {
    session,
    check: (source, options) => analyze(0, source, options),
    inspect: (source, options) => analyze(1, source, options)
  })
  function build(source, options) {
    return deliver(source, options)
  }
  function deliver(source, { chord = 'auto', atlas, layout = 'assembly', stepLayout = 'auto', view = 'iso' } = {}, sessionApi) {
    if (typeof source !== 'string') throw TypeError('Expected a script string')
    const input = new TextEncoder().encode(source)
    if (!input.length || input.length > 262144) throw RangeError('Expected 1–262144 UTF-8 bytes')
    if (chord !== 'auto' && (!Number.isInteger(chord) || chord < 1 || chord > 1000))
      throw RangeError('Expected auto or 1–1000 micrometres')
    const mode = ['compact', 'shared', 'rings', 'assembly', 'lightweight'].indexOf(layout)
    const step = ['auto', 'separate', 'grouped'].indexOf(stepLayout)
    if (step < 0) throw RangeError('Unknown STEP layout')
    const camera = ['iso', 'front', 'back', 'left', 'right', 'top'].indexOf(view)
    if (mode < 0 || camera < 0) throw RangeError('Unknown layout or view')
    if (atlas !== undefined && (!Number.isInteger(atlas) || atlas < 256 || atlas > 16384 || (atlas & (atlas - 1))))
      throw new RangeError('atlas size must be a power of two from 256 to 16384')
    const api = sessionApi ?? new WebAssembly.Instance(module, {}).exports
    const ptr = api.input(input.length)
    if (!ptr) throw Error('Cannot reserve input')
    new Uint8Array(api.memory.buffer, ptr, input.length).set(input)
    const quality = chord === 'auto' ? 0xffffffff : chord
    const flags = mode | (step << 8)
    const status = sessionApi
      ? api.run_cached(quality, flags, camera, atlas ?? 0)
      : atlas === undefined ? api.run(quality, flags, camera) : api.run_atlas(quality, flags, camera, atlas)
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
