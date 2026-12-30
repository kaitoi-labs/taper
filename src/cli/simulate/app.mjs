import { controls } from './controls.mjs'
import init from './mujoco.js'
import { Simulation } from './physics.mjs'
import { stage } from './scene.mjs'

const $ = id => document.getElementById(id)

async function start() {
  const [mj,xml] = await Promise.all([init(),fetch('./model.xml').then(r=>{
    if(!r.ok) throw Error('Model unavailable. Restart the command.')
    return r.text()
  })])
  const sim = new Simulation(mj, xml)
  let playing=false, last=0, changed=true
  const hint = 'Drag a moving part to pull it. Release to let go.'
  const view = stage(sim, $('scene'), {
    grab(b,name) { sim.sequence=null; play(true); $('hint').textContent='Pulling '+name },
    drop() { $('hint').textContent=hint; hover(-1) },
    hover
  })
  $('engine').className='ready'
  $('engine').textContent='MuJoCo '+mj.mj_versionString()
  $('name').textContent=sim.name
  document.title=sim.name+' · Motion lab'
  $('jcount').textContent=sim.joints.length+(sim.joints.length===1?' joint':' joints')
  function edit(fn) {
    play(false)
    fn()
    changed=true
  }
  const panel=controls(sim,view,edit,()=>{changed=true},()=>{if(!playing)play(true)})
  function hover(body) { panel.hover(body) }
  function play(on) {
    if(!on)view.release()
    playing=on
    last=performance.now()
    $('run').textContent=on?'Pause':'Run'
    $('run').classList.toggle('on',on)
  }
  $('run').onclick=()=>play(!playing)
  $('step').onclick=()=>{play(false);sim.advance(.01);changed=true}
  $('reset').onclick=()=>{play(false);sim.reset();changed=true}
  $('home').onclick=view.home
  $('proxy').onchange=e=>view.proxies(e.target.checked)
  $('points').onchange=e=>view.contacts(e.target.checked)
  document.addEventListener('visibilitychange',()=>{if(document.hidden)play(false)})
  window.addEventListener('keydown',e=>{
    if(e.ctrlKey||e.altKey||e.metaKey||e.repeat||e.target.matches('input,select'))return
    const key=e.key.toLowerCase()
    if(key===' '&&e.target.matches('button:focus-visible'))return
    const cmd={' ':'run',arrowright:'step',r:'reset',f:'home'}[key]
    if(cmd){e.preventDefault();$(cmd).click()}
  })
  function frame(now) {
    if (playing) {
      if (sim.advance((now-last)*.001*Number($('speed').value),view.grab())) play(false)
      changed=true
    }
    last=now
    if (changed) {
      panel.refresh()
      $('clock').textContent=sim.data.time.toFixed(2)+' s'
      $('count').textContent=sim.data.ncon
    }
    view.draw(changed)
    changed=false
    requestAnimationFrame(frame)
  }
  frame(performance.now())
  $('busy').hidden=true
}
start().catch(error=>{
  $('engine').textContent='Viewer unavailable'
  $('busy').textContent=String(error.message||error)
  console.error(error)
})
