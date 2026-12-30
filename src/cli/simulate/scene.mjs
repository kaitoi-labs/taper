import * as T from 'three'
import { OrbitControls } from './orbit.mjs'

function shape(m, i) {
  const type = m.geom_type[i], size = m.geom_size.subarray(i*3,i*3+3)
  if (type === 6) return new T.BoxGeometry(...size.map(x=>x*2))
  if (type === 5) return new T.CylinderGeometry(size[0],size[0],2*size[1],48).rotateX(Math.PI/2)
  if (type !== 7) throw Error('Unsupported export shape')
  const j = m.geom_dataid[i], v = 3*m.mesh_vertadr[j], f = 3*m.mesh_faceadr[j]
  return creasedMesh(m.mesh_vert.subarray(v,v+3*m.mesh_vertnum[j]),
    m.mesh_face.subarray(f,f+3*m.mesh_facenum[j]))
}

// The physics compiler welds coincident vertices. Split the display normals across
// creases without changing triangle positions or any of the collision geometry.
function creasedMesh(vertices, faces) {
  const positions=[], indices=[], groups=new Map()
  const a=new T.Vector3(), b=a.clone(), c=a.clone()
  for (let f=0;f<faces.length;f+=3) {
    a.fromArray(vertices,faces[f]*3)
    b.fromArray(vertices,faces[f+1]*3)
    c.fromArray(vertices,faces[f+2]*3)
    const normal=b.sub(a).cross(c.sub(a)).normalize()
    for (let k=0;k<3;k++) {
      const i=faces[f+k]
      let fans=groups.get(i)
      if (!fans) groups.set(i,fans=[])
      let fan=fans.find(g=>g.normal.dot(normal)>.7)
      if (!fan) {
        fan={normal:normal.clone(),index:positions.length/3}
        fans.push(fan)
        positions.push(vertices[3*i],vertices[3*i+1],vertices[3*i+2])
      }
      indices.push(fan.index)
    }
  }
  const geometry=new T.BufferGeometry()
  geometry.setAttribute('position',new T.Float32BufferAttribute(positions,3))
  geometry.setIndex(indices)
  geometry.computeVertexNormals()
  return geometry
}

function part(sim, i) {
  const m = sim.model, b = m.geom_bodyid[i], mat = m.geom_matid[i]
  const collision = m.geom_group[i] === 3
  const rgba = mat >= 0 ? m.mat_rgba.subarray(4*mat,4*mat+4) : m.geom_rgba.subarray(4*i,4*i+4)
  const color = collision ? new T.Color(sim.movable(b) ? 0x128b80 : 0x798693) :
    new T.Color().setRGB(...rgba.slice(0,3),T.SRGBColorSpace)
  const opacity = collision ? 1 : rgba[3]
  const mesh = new T.Mesh(shape(m,i),new T.MeshStandardMaterial({
    color,opacity,transparent:opacity<1,depthWrite:opacity>=1,
    roughness:mat<0 ? .6 : m.mat_roughness[mat], metalness:mat<0 ? 0 : m.mat_metallic[mat]
  }))
  mesh.name = sim.geoms[i]
  mesh.userData = {body:b, collision}
  mesh.visible = !collision
  mesh.castShadow = mesh.receiveShadow = opacity >= 1
  mesh.geometry.computeBoundingBox()
  mesh.matrixAutoUpdate = false
  return mesh
}

export function stage(sim, canvas, events) {
  const m = sim.model, d = sim.data, scene = new T.Scene()
  const camera = new T.OrthographicCamera()
  camera.up.set(0,0,1)
  const renderer = new T.WebGLRenderer({canvas, antialias:true, alpha:true})
  renderer.setPixelRatio(Math.min(2, devicePixelRatio))
  renderer.shadowMap.enabled = true
  renderer.shadowMap.type = T.PCFSoftShadowMap
  const controls = new OrbitControls(camera,canvas)
  controls.minZoom = .25
  controls.maxZoom = 20
  const parts = Array.from({length:m.ngeom},(_,i)=>part(sim,i))
  for (const mesh of parts) scene.add(mesh)

  function sync() {
    const x = d.geom_xmat, p = d.geom_xpos
    parts.forEach((mesh,i)=>{
      const k=i*9, j=i*3
      mesh.matrix.set(x[k],x[k+1],x[k+2],p[j], x[k+3],x[k+4],x[k+5],p[j+1],
        x[k+6],x[k+7],x[k+8],p[j+2], 0,0,0,1)
      mesh.matrixWorldNeedsUpdate = true
    })
  }

  // Bound only the actual surfaces. Collision proxies can be deliberately oversized.
  const bounds = new T.Box3()
  for (const q of [sim.home, ...sim.poses.map(p=>p.q)]) {
    sim.reset(q)
    sync()
    for (const mesh of parts) if (mesh.visible)
      bounds.union(mesh.geometry.boundingBox.clone().applyMatrix4(mesh.matrix))
  }
  sim.reset()
  sync()
  if (bounds.isEmpty()) throw Error('No visible parts in this mechanism.')
  const center = bounds.getCenter(new T.Vector3())
  const span = bounds.getSize(new T.Vector3()).length()
  const sky = new T.HemisphereLight(0xffffff,0xe0dcd2,1.86)
  sky.position.set(0,0,1)
  const sun = new T.DirectionalLight(0xfffaf3,2.35)
  sun.position.set(-1,-1.5,3).multiplyScalar(span).add(center)
  sun.target.position.copy(center)
  sun.castShadow = true
  sun.shadow.mapSize.set(1536,1536)
  Object.assign(sun.shadow.camera,{left:-span,right:span,top:span,bottom:-span,near:.1*span,far:6*span})
  sun.shadow.bias = -.00012
  sun.shadow.normalBias = .0004 * span
  const rim = new T.DirectionalLight(0xf4fcff,1.3)
  rim.position.set(1,.7,.8)
  const floor = new T.Mesh(new T.PlaneGeometry(12*span,12*span),new T.ShadowMaterial({opacity:.22}))
  floor.receiveShadow = true
  floor.position.copy(center)
  floor.position.z = bounds.min.z - span*.0004
  const grid = new T.GridHelper(5*span,100,0xb4b3a5,0xb4b3a5)
  grid.rotation.x = Math.PI/2
  grid.material.transparent = true
  grid.material.opacity = .21
  grid.material.depthWrite = false
  grid.position.copy(floor.position)
  scene.add(sky,sun,sun.target,rim,floor,grid)

  let dirty = true, grab = null, selected = -1, contacts = false
  function resize() {
    const w=canvas.clientWidth, h=canvas.clientHeight
    if (!w || !h) return
    const half = span * Math.max(.50,.65*h/w)
    Object.assign(camera,{left:-half*w/h,right:half*w/h,top:half,bottom:-half,near:.005*span,far:8*span})
    camera.updateProjectionMatrix()
    renderer.setSize(w,h,false)
    dirty = true
  }
  new ResizeObserver(resize).observe(canvas)
  controls.addEventListener('change',()=>{dirty=true})
  function home() {
    camera.position.set(.49,-1,.55).normalize().multiplyScalar(3*span).add(center)
    controls.target.copy(center)
    camera.zoom=1
    controls.update()
    resize()
  }
  home()

  const line = new T.Line(new T.BufferGeometry().setFromPoints([new T.Vector3(),new T.Vector3()]),
    new T.LineBasicMaterial({color:0xd4460f,depthTest:false,transparent:true}))
  line.renderOrder = 9
  line.frustumCulled = false
  const dots = new T.InstancedMesh(new T.SphereGeometry(.008*span,16,12),
    new T.MeshBasicMaterial({color:0xed4900,depthTest:false,transparent:true}),128)
  dots.renderOrder=10
  dots.frustumCulled=false
  scene.add(line,dots)
  const ray = new T.Raycaster(), plane = new T.Plane()
  function cast(e) {
    const r=canvas.getBoundingClientRect()
    ray.setFromCamera({x:2*(e.clientX-r.left)/r.width-1,y:1-2*(e.clientY-r.top)/r.height},camera)
    return ray.intersectObjects(parts,false).find(hit=>hit.object.visible)
  }
  function select(body) {
    if (selected===body) return
    selected=body
    for (const mesh of parts)
      mesh.material.emissive.setHex(mesh.userData.body===body ? 0x753006 : 0)
    dirty=true
  }
  function release() {
    if (!grab) return
    const id=grab.id
    grab=null
    if (canvas.hasPointerCapture(id)) canvas.releasePointerCapture(id)
    canvas.style.cursor='grab'
    controls.enabled=true
    dirty=true
    select(-1)
    events.drop()
  }
  canvas.addEventListener('pointerdown',e=>{
    if (e.button || !e.isPrimary || grab) return
    const hit=cast(e)
    if (!hit || !sim.movable(hit.object.userData.body)) return
    const body=hit.object.userData.body, p=hit.point
    const frame=new T.Matrix3().fromArray(d.xmat,9*body) // column-major read gives R transpose
    const local=p.clone().sub(new T.Vector3().fromArray(d.xpos,3*body)).applyMatrix3(frame)
    plane.setFromNormalAndCoplanarPoint(camera.getWorldDirection(new T.Vector3()),p)
    e.preventDefault()
    e.stopImmediatePropagation()
    controls.enabled=false
    canvas.setPointerCapture(e.pointerId)
    canvas.style.cursor='grabbing'
    grab={body,id:e.pointerId,local:local.toArray(),goal:p.toArray()}
    select(body)
    events.grab(body,hit.object.name)
  },true)
  canvas.addEventListener('pointermove',e=>{
    if (!e.isPrimary) return
    if (!grab && e.buttons) return
    const hit=cast(e)
    if (!grab) {
      const b=hit?.object.userData.body
      const canPull=b!=null && sim.movable(b)
      canvas.style.cursor=canPull?'move':'grab'
      select(canPull?b:-1)
      events.hover(canPull?b:-1)
    } else {
      const p=ray.ray.intersectPlane(plane,new T.Vector3())
      if (p) grab.goal=p.toArray()
    }
  })
  canvas.addEventListener('pointerleave',()=>{if (!grab) {select(-1);events.hover(-1)}})
  for (const name of ['pointercancel','pointerup','lostpointercapture'])
    canvas.addEventListener(name,e=>{if (grab?.id===e.pointerId) release()},true)
  window.addEventListener('blur',release)
  function draw(changed) {
    if (!dirty && !changed && !grab) return
    if (changed) sync()
    line.visible=!!grab
    dots.count=0
    const dot=p=>dots.setMatrixAt(dots.count++,new T.Matrix4().makeTranslation(p[0],p[1],p[2]))
    if (grab) {
      const p=sim.point(grab), a=line.geometry.attributes.position
      a.setXYZ(0,...p)
      a.setXYZ(1,...grab.goal)
      a.needsUpdate=true
      dot(p)
    }
    if (contacts && d.ncon) {
      const all=d.contact
      for (let i=0;i<d.ncon && dots.count<128;i++) {
        const c=all.get(i)
        dot(c.pos)
        c.delete()
      }
      all.delete()
    }
    dots.instanceMatrix.needsUpdate=true
    renderer.render(scene,camera)
    dirty=false
  }
  return {draw,home,release,select,grab:()=>grab,
    contacts(on){contacts=on;dirty=true},
    proxies(on){for(const mesh of parts) mesh.visible=mesh.userData.collision===on;dirty=true}}
}
