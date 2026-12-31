// Optional browser adapter. Importing the ordinary engine never imports Three.js.
import { BufferAttribute, BufferGeometry, FileLoader, Group, Loader, Mesh } from 'three'
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js'

// Our encoder emits tightly packed accessors and one indexed primitive per
// mesh. Share typed views of the worker transfer. Keep Three's material,
// image, reflection and node handling on both paths.
function streams({ document, buffer }) {
  return parser => {
    const attrs = new Map()
    function attribute(index) {
      if (!attrs.has(index)) {
        const a = document.accessors[index], view = document.bufferViews[a.bufferView]
        const ArrayType = { 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array }[a.componentType]
        const size = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 }[a.type]
        const array = new ArrayType(buffer, view.byteOffset, a.count * size)
        attrs.set(index, new BufferAttribute(array, size, a.normalized === true))
      }
      return attrs.get(index)
    }
    return {
      name: 'DisplayBuffers',
      async loadBufferView(index) {
        // Only embedded images need a separate byte range.
        const v = document.bufferViews[index]
        return buffer.slice(v.byteOffset, v.byteOffset + v.byteLength)
      },
      async loadMesh(index) {
        const [p] = document.meshes[index].primitives
        const geometry = new BufferGeometry()
        const keys = { POSITION: 'position', NORMAL: 'normal', COLOR_0: 'color', TEXCOORD_0: 'uv', TEXCOORD_1: 'uv1' }
        for (const [key, i] of Object.entries(p.attributes)) geometry.setAttribute(keys[key], attribute(i))
        geometry.setIndex(attribute(p.indices))
        geometry.computeBoundingBox()
        geometry.computeBoundingSphere()
        const mesh = new Mesh(geometry, await parser.getDependency('material', p.material))
        parser.assignFinalMaterial(mesh)
        parser.associations.set(mesh, { meshes: index, primitives: 0 })
        return mesh
      }
    }
  }
}

function release(scene) {
  const resources = new Set()
  scene.traverse(object => {
    if (!object.isMesh) return
    resources.add(object.geometry)
    resources.add(object.material)
    for (const value of Object.values(object.material)) {
      if (value?.isTexture) resources.add(value)
    }
  })
  for (const item of resources) {
    item.dispose()
    if (item.isTexture) item.image?.close?.()
  }
}

// Serialize edits so every patch starts from the last successfully displayed
// script, even if the previous patch rejected or is still being decoded.
class Model extends Group {
  #worker = new Worker(new URL('./three-worker.mjs', import.meta.url), { type: 'module' })
  #scene
  #pending
  #tail = Promise.resolve()
  #source
  #options
  #manager
  constructor(source, options, manager) {
    super()
    this.#source = source
    this.#options = { ...options }
    this.#manager = manager
  }
  get source() { return this.#source }
  getPart(path) {
    let part
    this.#scene?.traverse(child => {
      if (child.isMesh && child.userData.name === path) part = child
    })
    return part
  }
  async setSource(source) {
    if (typeof source !== 'string') throw TypeError('Expected a script string')
    return this.#enqueue('display', {}, source)
  }
  getParameters() { return this.#enqueue('params', {}) }
  getChanges(values) { return this.#enqueue('changes', values) }
  setParameters(values) { return this.#enqueue('display', values) }
  async #enqueue(action, values, source) {
    const set = Object.entries(values).map(([key, value]) => {
      if (!/^[a-zA-Z_][a-zA-Z0-9_]*$/.test(key) ||
          !(typeof value === 'string' || Number.isFinite(value)))
        throw TypeError('Expected named parameters with string or numeric values')
      return key + '=' + value
    })
    const update = this.#tail.then(() => this.#request(action, set, source ?? this.#source))
    this.#tail = update.catch(() => {})
    return update
  }
  async #request(action, set, source) {
    if (!this.#worker) throw Error('Model disposed')
    const job = await new Promise((resolve, reject) => {
      this.#pending = reject
      this.#worker.onmessage = ({ data }) => data.error ? reject(Error(data.error)) : resolve(data)
      this.#worker.onerror = event => reject(Error(event.message || 'Unable to start model worker'))
      this.#worker.postMessage({ action, source, set, options: this.#options })
    }).finally(() => { this.#pending = undefined })
    if (action !== 'display') return job.result
    const loader = new GLTFLoader(this.#manager)
    if (job.document) loader.register(streams(job))
    const { scene } = await loader.parseAsync(job.document ?? job.glb.buffer, '')
    if (!this.#worker) {
      release(scene)
      throw Error('Model disposed')
    }
    const previous = this.#scene
    this.#scene = scene
    this.#source = job.source
    if (previous) {
      this.remove(previous)
      release(previous)
    }
    this.add(scene)
    return this
  }
  dispose() {
    this.#worker?.terminate()
    this.#worker = undefined
    this.#pending?.(Error('Model disposed'))
    if (this.#scene) {
      this.remove(this.#scene)
      release(this.#scene)
      this.#scene = undefined
    }
  }
}

export class ModelLoader extends Loader {
  options = {}
  load(url, onLoad, onProgress, onError) {
    const file = new FileLoader(this.manager)
      .setPath(this.path).setRequestHeader(this.requestHeader).setWithCredentials(this.withCredentials)
    // Keep the manager open until the worker and embedded images finish too.
    this.manager.itemStart(url)
    file.load(url, text => {
      this.parseAsync(text).then(onLoad, error => {
        this.manager.itemError(url)
        onError?.(error)
      }).finally(() => this.manager.itemEnd(url))
    }, onProgress, error => {
      this.manager.itemEnd(url)
      onError?.(error)
    })
  }
  async parseAsync(source) {
    const model = new Model(source, this.options, this.manager)
    try {
      return await model.setParameters({})
    } catch (error) {
      model.dispose()
      throw error
    }
  }
}
