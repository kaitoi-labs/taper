// All sliders are derived from joint addresses and SI values in the compiled model.
// Pose inputs stage an initial condition. Target inputs command the live actuators.
function range(parent, title, min, max, value, format, change) {
  const label = document.createElement('label')
  const caption = document.createElement('div')
  const name = document.createElement('b')
  const output = document.createElement('output')
  const input = document.createElement('input')
  label.className = 'field'
  name.textContent = title
  input.setAttribute('aria-label', title)
  Object.assign(input, {type:'range', min, max, step:'any'})
  caption.append(name,output)
  label.append(caption,input)
  parent.append(label)
  function display(n) {
    const text = format(n)
    if (output.textContent === text) return
    input.value = n
    input.setAttribute('aria-valuetext', text)
    input.style.setProperty('--at', 100 * (Number(input.value)-min)/(max-min)+'%')
    output.textContent = text
  }
  input.oninput = () => {
    const n = Number(input.value)
    display(n)
    change(n)
  }
  display(value)
  return {label, input, display}
}

const $ = id => document.getElementById(id)
const decimal = n => String(Number(n.toFixed(3)))

export function controls(sim, view, edit, update, resume) {
  const stop = $('stop')
  $('sequences').hidden = !sim.sequences.size
  for (const name of sim.sequences.keys()) {
    const button = document.createElement('button')
    button.textContent = 'Run '+name
    button.onclick = () => { sim.start(name); resume() }
    $('runs').insertBefore(button, stop)
  }
  stop.onclick = () => edit(() => { sim.sequence = null })
  function progress(run) {
    if (!sim.sequences.size) return
    stop.hidden = !run?.active
    $('progress').textContent = run ? (run.index+1)+' / '+run.steps.length : 'Simulated time'
    const {failure, step, contact, active} = run || {}
    const holding = contact && step.action === 'move'
    const action = holding ? 'Grip verified' : step?.action
    const status = failure ? failure+' · stopped' : !run ? 'Ready'
      : active ? step.pose+' · '+action : 'Complete · '+step.pose
    if ($('outcome').textContent !== status) {
      $('outcome').classList.toggle('failed', !!failure)
      $('outcome').textContent = status
    }
    const place = run?.pending || sim.placement
    const gap = Number.isFinite(place?.minimum) ? ' · Min gap '+place.minimum.toFixed(3)+' mm' : ''
    const turn = run?.grip?.frames ? ' · Rotation '+run.rotation.toFixed(2)+'°' : ''
    const note = !run ? 'Runs from the current state. Reset to start over.'
      : place && Number.isFinite(place.error) ? 'Offset '+place.error.toFixed(3)+' mm'+gap
      : !active && !failure && step.action === 'release' ? 'Pads unloaded · support detected'
      : contact ? (!active && !failure ? 'Grip verified · ' : '')+
        'Pads '+contact.force.map(f=>f.toFixed(1)).join(' / ')+' N · Drift '+run.drift.toFixed(2)+' mm'+turn
      : 'Motor targets only · '+step.ms+' ms'
    if ($('observations').textContent !== note) $('observations').textContent = note
  }
  const drives = sim.motors.map(motor => {
    const {i,joint:j,unit,limit} = motor
    const field = range($('targets'),j.name+' target',j.lo,j.hi,sim.data.ctrl[i]*j.scale,
      n => Number(n.toFixed(2))+' '+j.unit, n => { sim.target(motor,n); resume() })
    const force = document.createElement('small')
    field.label.querySelector('b').append(' ',force)
    field.label.title = 'Limit ±'+decimal(limit)+' '+unit
    return () => {
      field.display(sim.data.ctrl[i]*j.scale)
      const text=Number(sim.data.actuator_force[i].toFixed(3))+' / '+decimal(limit)+' '+unit
      if (force.textContent!==text) force.textContent=text
    }
  })
  if (drives.length) {
    $('drive').hidden=false
    for (const pose of sim.poses) {
      const b=document.createElement('button')
      b.textContent=pose.name
      b.title='Drive to '+pose.name
      b.onclick=()=>{sim.drive(pose.q);resume()}
      $('commands').append(b)
    }
  }
  const heights = sim.loose.map(({name,q}) => {
    const line=document.createElement('div')
    const out=document.createElement('output')
    line.append(name,out)
    $('loose').append(line)
    $('loose').hidden=false
    return () => {
      const text=((sim.data.qpos[q+2]-sim.home[q+2])*1000).toFixed(2)+' mm'
      if (out.textContent!==text) out.textContent=text
    }
  })
  const rows = sim.joints.map(j => {
    const units = n => decimal(n)+' '+j.unit
    const field = range($('joints'),j.name,j.lo,j.hi,sim.home[j.q]*j.scale,
      n => Number(n.toFixed(2))+' '+j.unit, n => edit(()=>sim.pose(j,n)))
    const detail = (j.hinge?'Hinge':'Slide')+' · '+units(j.lo)+' to '+units(j.hi)
    field.label.title = detail+' · '+sim.bodies[j.body]
    field.label.querySelector('b').append(' ', Object.assign(document.createElement('small'),{textContent:detail}))
    field.label.onpointerenter = () => view.select(j.body)
    field.label.onpointerleave = () => view.select(-1)
    return {j,...field}
  })
  const buttons = sim.poses.map(pose => {
    const b=document.createElement('button')
    b.textContent=pose.name
    b.onclick=()=>edit(()=>sim.reset(pose.q))
    $('poses').append(b)
    return b
  })
  $('context').textContent=drives.length
    ? 'Stage a pose here to pause and reset. Use Drive above to move under power.'
    : 'Setting a joint or pose pauses motion. Press Run to release it under gravity.'
  const factors=[1,1,1]
  const apply=()=>{sim.settings(...factors);update()}
  const settings=['Gravity','Joint damping','Sliding friction'].map((name,i)=>
    range($('physics'),name,0,i===1?4:2,1,n=>n.toFixed(2)+'×',n=>{
      factors[i]=n
      apply()
    }))
  $('defaults').onclick=()=>{
    factors.fill(1)
    for(const field of settings) field.display(1)
    apply()
  }
  return {
    hover(b) { for(const row of rows) row.label.classList.toggle('active',row.j.body===b) },
    refresh() {
      progress(sim.sequence)
      for (const refresh of drives) refresh()
      for (const refresh of heights) refresh()
      const q=sim.data.qpos
      for (const {j,display} of rows) display(q[j.q]*j.scale)
      buttons.forEach((b,i)=>{
        const active=sim.poses[i].q.every((value,j)=>Math.abs(value-q[j])<1e-9)
        if (b.ariaPressed!==String(active)) b.ariaPressed=String(active)
      })
    }
  }
}
