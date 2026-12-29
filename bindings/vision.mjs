// A lazy, isolated guest. Cache compiled code, never a previous request's memory.
async function defaultBytes() {
  const url = new URL('./vision.wasm', import.meta.url)
  if (url.protocol === 'file:') {
    const files = 'node:fs/promises'
    return (await import(/* @vite-ignore */ files)).readFile(url)
  }
  const response = await fetch(url)
  if (!response.ok) throw Error('vision_module_unavailable')
  return response.arrayBuffer()
}

export function createVision(load = defaultBytes) {
  let compiled
  return async function review(job, frames) {
    if (!Array.isArray(frames) || ![1, 2, 3].includes(frames.length)) throw Error('frame_count')
    if (frames.some(f => !(f instanceof Uint8Array) || !f.length || f.length > 12 * 1024 * 1024))
      throw RangeError('invalid_frame')
    // Pass file bytes through unchanged. Rust alone validates the plan, including
    // UTF-8, duplicate fields and finite numbers, on both command lines.
    const request = job instanceof Uint8Array ? job : new TextEncoder().encode(JSON.stringify(job))
    if (!request.length || request.length > 16384) throw RangeError('plan_limit')
    compiled ??= Promise.resolve().then(load).then(bytes => WebAssembly.compile(bytes))
      .catch(() => { compiled = undefined; throw Error('vision_module_unavailable') })
    const api = new WebAssembly.Instance(await compiled, {}).exports
    for (const bytes of [request, ...frames]) {
      const ptr = api.reserve(bytes.length)
      if (!ptr) throw RangeError('input_limit')
      new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes)
    }
    const status = api.execute()
    const read = k => new Uint8Array(api.memory.buffer, api.result_ptr(k), api.result_len(k))
    const facts = JSON.parse(new TextDecoder('utf-8', {fatal:true}).decode(read(0)))
    if (status) throw Error(facts.error)
    return {facts, png:read(1).slice(), allocatedBytes:api.memory.buffer.byteLength}
  }
}
