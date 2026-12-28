// Separate entry point. Importing the package or this file loads no WebAssembly.
async function defaultBytes() {
  const url = new URL('./mechanism.wasm', import.meta.url)
  if (url.protocol === 'file:') {
    const files = 'node:fs/promises'
    return (await import(/* @vite-ignore */ files)).readFile(url)
  }
  const response = await fetch(url)
  if (!response.ok) throw Error('Cannot load mechanism module (' + response.status + ')')
  return response.arrayBuffer()
}

// Share compiled code only. A failed check or memory growth never affects the next call.
export async function createMechanism(bytes) {
  const module = await WebAssembly.compile(bytes === undefined ? await defaultBytes() : bytes)
  if (!WebAssembly.Module.exports(module).some(e => e.name === 'mechanism' && e.kind === 'function'))
    throw TypeError('Expected mechanism.wasm')
  function run(source, pose, mjcf, { chord = 5, companion } = {}) {
    if (!Number.isInteger(chord) || chord < 1 || chord > 100)
      throw RangeError('chord must be 1..100 micrometres')
    const fields = companion === undefined ? [source, pose] : [source, pose, companion]
    if (fields.some(s => typeof s !== 'string' || s.includes('\0') || !s.isWellFormed()))
      throw TypeError('Expected NUL-free Unicode strings')
    if (fields.some(s => s.length > 1048576)) throw RangeError('Mechanism request exceeds 1 MiB')
    const input = new TextEncoder().encode(fields.join('\0'))
    const api = new WebAssembly.Instance(module, {}).exports
    const ptr = api.request(input.length)
    if (!ptr) throw RangeError('Mechanism request exceeds 1 MiB')
    new Uint8Array(api.memory.buffer, ptr, input.length).set(input)
    const code = api.mechanism(chord, Number(mjcf))
    const text = new TextDecoder('utf-8', {fatal:true, ignoreBOM:true})
      .decode(new Uint8Array(api.memory.buffer, api.result_ptr(), api.result_len()))
    if (code !== 0 && !(code === 2 && !pose && !mjcf)) throw Error(text)
    return {text, status:code}
  }
  const inspectRaw = (source, options) => run(source, '', false, options)
  return {
    inspectRaw,
    inspect: (source, options) => JSON.parse(inspectRaw(source, options).text),
    pose(source, name, options) {
      if (typeof name !== 'string' || !name) throw TypeError('Expected a pose name')
      return run(source, name, false, options).text
    },
    mjcf: (source, options) => run(source, '', true, options).text
  }
}
