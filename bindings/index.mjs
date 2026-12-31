// Ordinary calls are isolated. Each opt-in edit session owns a separate instance.
export async function createEngine(bytes) {
  if (bytes === undefined) {
    const url = new URL('./engine.wasm', import.meta.url)
    if (url.protocol === 'file:') {
      // Keep Node's file reader out of single-file browser worker builds.
      const files = 'node:fs/promises'
      bytes = await (await import(/* @vite-ignore */ files)).readFile(url)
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
    if (!ptr) throw RangeError('Report request exceeds 3 MiB')
    new Uint8Array(api.memory.buffer, ptr, input.length).set(input)
    const status = api.analyze(mode)
    const text = new TextDecoder().decode(new Uint8Array(api.memory.buffer, api.result_ptr(0), api.result_len(0)))
    if (status) throw Error(text)
    return JSON.parse(text)
  }
  function session() {
    let api
    function clear() { api = undefined }
    function edit(source, options, display = false) {
      try {
        api ??= new WebAssembly.Instance(module, {}).exports
        return deliver(source, options, api, display)
      } catch (error) {
        clear()
        throw error
      }
    }
    return Object.assign((source, options) => edit(source, options), {
      clear,
      display: (source, options) => edit(source, options, 'display'),
      geometry: (source, options) => edit(source, options, 'geometry')
    })
  }
  const cameras = ['iso', 'front', 'back', 'left', 'right', 'top']
  function views(source, selected) {
    return render(source, selected, 0).images
  }
  function render(source, selected = ['iso', 'front', 'top'], draft) {
    if (!Array.isArray(selected) || !selected.length || new Set(selected).size !== selected.length)
      throw RangeError('Select one or more distinct views')
    const indices = selected.map(direction)
    const api = new WebAssembly.Instance(module, {}).exports
    upload(api, source)
    const status = api.views(indices.reduce((mask, camera) => mask | (1 << camera), draft))
    if (status) message(api, status)
    const images = Object.fromEntries(indices.map(i => [cameras[i], result(api, 7 + i)]))
    return { images, draft: draft ? JSON.parse(message(api, status)) : [] }
  }
  function preview(source, { width = 900, height = 600, view = 'iso' } = {}) {
    if (![width, height].every(v => Number.isInteger(v) && v > 0 && v <= 2048) || width * height > 1048576)
      throw RangeError('Expected 1–2048 pixels per side and at most 1048576 pixels')
    const api = new WebAssembly.Instance(module, {}).exports
    const camera = direction(view)
    upload(api, source)
    const status = api.preview(width, height, camera)
    const info = message(api, status)
    return { ...JSON.parse(info), ppm: result(api, 4) }
  }
  return Object.assign(build, {
    preview, views,
    draft: (source, selected) => render(source, selected, 256),
    display: (source, options) => deliver(source, options, undefined, 'display'),
    geometry: (source, options) => deliver(source, options, undefined, 'geometry'),
    params: source => analyze(3, source),
    seats: (source, options) => analyze(4, source, options),
    edit: (source, set) => analyze(2, source, { set }),
    session,
    check: (source, options) => analyze(0, source, options),
    inspect: (source, options) => analyze(options?.draft ? 5 : 1, source, options)
  })
  function build(source, options) {
    return deliver(source, options)
  }
  function deliver(source, { chord = 'auto', atlas, layout = 'assembly', stepLayout = 'auto', view = 'iso' } = {}, sessionApi, display = false) {
    if (chord !== 'auto' && (!Number.isInteger(chord) || chord < 1 || chord > 1000))
      throw RangeError('Expected auto or 1–1000 micrometres')
    const mode = ['compact', 'shared', 'rings', 'assembly', 'lightweight'].indexOf(layout)
    const step = ['auto', 'separate', 'grouped'].indexOf(stepLayout)
    if (step < 0) throw RangeError('Unknown STEP layout')
    const camera = direction(view)
    if (mode < 0) throw RangeError('Unknown layout or view')
    if (atlas !== undefined && (!Number.isInteger(atlas) || atlas < 256 || atlas > 16384 || (atlas & (atlas - 1))))
      throw new RangeError('atlas size must be a power of two from 256 to 16384')
    const api = sessionApi ?? new WebAssembly.Instance(module, {}).exports
    upload(api, source)
    const quality = chord === 'auto' ? 0xffffffff : chord
    if (display) {
      const split = display === 'geometry'
      const status = api.display(quality, mode, atlas ?? 0, Number(split))
      if (split) return {
        message: message(api, status),
        document: JSON.parse(new TextDecoder().decode(result(api, 5))),
        buffer: result(api, 6).buffer
      }
      return { message: message(api, status), glb: result(api, 1) }
    }
    const flags = mode | (step << 8)
    const status = sessionApi
      ? api.run_cached(quality, flags, camera, atlas ?? 0)
      : atlas === undefined ? api.run(quality, flags, camera) : api.run_atlas(quality, flags, camera, atlas)
    return { message: message(api, status), glb: result(api, 1), step: result(api, 2), stl: result(api, 3), ppm: result(api, 4) }
  }
  function direction(view) {
    const camera = cameras.indexOf(view)
    if (camera < 0) throw RangeError('Unknown layout or view')
    return camera
  }
  function upload(api, source) {
    if (typeof source !== 'string') throw TypeError('Expected a script string')
    const input = new TextEncoder().encode(source)
    if (!input.length || input.length > 1048576) throw RangeError('Expected 1–1048576 UTF-8 bytes')
    const ptr = api.input(input.length)
    if (!ptr) throw Error('Cannot reserve input')
    new Uint8Array(api.memory.buffer, ptr, input.length).set(input)
  }
  function result(api, i) {
    const start = api.result_ptr(i), size = api.result_len(i)
    if (!start || !size) throw Error('Missing result')
    return new Uint8Array(api.memory.buffer, start, size).slice()
  }
  function message(api, status) {
    const text = new TextDecoder().decode(result(api, 0))
    if (status) throw Error(text)
    return text
  }
}
