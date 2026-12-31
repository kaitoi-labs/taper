// One worker owns one editable design. Register the handler before loading WASM.
import { createEngine } from './index.mjs'

let ready
self.onmessage = async ({ data: { action, source, set, options } }) => {
  try {
    ready ??= createEngine().then(engine => ({ engine, edit: engine.session() }))
    const { engine, edit } = await ready
    if (action === 'params') return self.postMessage({ result: engine.params(source) })
    if (action === 'changes') return self.postMessage({ result: engine.inspect(source, { set }).changes })
    if (set.length) source = engine.edit(source, set)
    if (options.direct) {
      const { document, buffer } = edit.geometry(source, options)
      self.postMessage({ source, document, buffer }, [buffer])
    } else {
      const { glb } = edit.display(source, options)
      self.postMessage({ source, glb }, [glb.buffer])
    }
  } catch (error) {
    self.postMessage({ error: error.message })
  }
}
