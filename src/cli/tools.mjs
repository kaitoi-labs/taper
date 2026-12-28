// Host-only commands, shared by the npm and native CLIs. Never run on package install.
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, join } from 'node:path'

const pillow = 'pillow==12.3.0'
const vision = ['numpy==2.2.6', pillow, 'opencv-python-headless==4.12.0.88']
const full = [...vision, 'scipy==1.17.1', 'trimesh==5.0.0', 'rtree==1.4.1', 'shapely==2.1.2',
  'cadquery-ocp-novtk==8.0.1.1.0', 'cadquery-ocp-proxy==8.0.1.1.0']
const win = process.platform === 'win32'
const pyPath = dir => join(dir, win ? 'Scripts/python.exe' : 'bin/python')
const probe = `
import sys,json
if sys.version_info < (3,11): sys.exit(1)
def works(modules):
    try:
        for module in modules.split(): __import__(module)
        return True
    except Exception:
        return False
print(json.dumps(dict(path=sys.executable,version=sys.version.split()[0],
    landmarks=works("PIL.Image"), tracing=works("numpy cv2"),
    assembly=works("numpy trimesh scipy.spatial rtree shapely") and hasattr(__import__("shapely"),"polygons"),
    step=works("OCP.STEPControl OCP.BRepAlgoAPI"))))
`
const groups = {landmarks:'Optional Python image tools',tracing:'Mark tracing',assembly:'Assembly checks',step:'STEP fit checks'}
function capture(command, args, timeout=15000) {
  const result = spawnSync(command, args, {encoding:'utf8',timeout,windowsHide:true})
  if (result.status === 0) return result.stdout.trim()
}
function inspect(command, args=[]) {
  const raw = capture(command, [...args, '-I', '-B', '-c', probe],120000)
  if (raw) try { return JSON.parse(raw.split('\n').at(-1)) } catch {}
}
function managed(base) {
  let key
  try { key = readFileSync(join(base,'current'),'utf8') } catch { return }
  if (/^env-[a-zA-Z0-9]{6}$/.test(key)) return inspect(pyPath(join(base,key)))
}
function systemPython() {
  return inspect('python3') || (win && inspect('py',['-3'])) || inspect('python') || undefined
}
// Each larger setup includes the smaller one. Reuse an existing environment
// when it already satisfies the request, even without a network connection.
const profiles = new Map([
  ['--replay', {packages:[pillow], checks:['landmarks']}],
  ['--vision', {packages:vision, checks:['landmarks','tracing']}],
  [undefined, {packages:full, checks:Object.keys(groups)}]
])
const missing = (py,checks) => checks.filter(key => !py?.[key])
function command(file, args, env=process.env) {
  const result = spawnSync(file, args, {env, stdio:['ignore','inherit','inherit'], windowsHide:true,timeout:300000})
  if (result.error) throw result.error
  if (result.status !== 0) throw Error('Setup failed during ' + args[0] + '. Check the network and supported Python wheels.')
}

// Only needed on hosts without either a usable Python or uv. Verify the exact
// upstream archive before extracting the single executable in a private folder.
const releases = {
  'darwin-arm64': ['uv-aarch64-apple-darwin.tar.gz', '437a7d498dd6564d5bf986074249ba1fc600e73da55ae04d7bd4c24d5f149b95'],
  'win32-arm64': ['uv-aarch64-pc-windows-msvc.zip', '6a3eec4105c775dd87c11ef8ec41564648273751ff807c8955c24ddbcc636d03'],
  'linux-arm64': ['uv-aarch64-unknown-linux-gnu.tar.gz', '23003df007937dd607409c8ddf010baa82bad2673e60e254632ca5b04edcce13'],
  'darwin-x64': ['uv-x86_64-apple-darwin.tar.gz', 'ff90020b554cf02ef8008535c9aab6ef27bb7be6b075359300dec79c361df897'],
  'win32-x64': ['uv-x86_64-pc-windows-msvc.zip', '9ee74df98582f37fdd6069e1caac80d2616f9a489f5dbb2b1c152f30be69c58e'],
  'linux-x64': ['uv-x86_64-unknown-linux-gnu.tar.gz', '5a360b0de092ddf4131f5313d0411b48c4e95e8107e40c3f8f2e9fcb636b3583']
}
async function bootstrap(dir) {
  const entry = releases[process.platform+'-'+process.arch]
  if (!entry) throw Error('Install uv or Python 3.11–3.13 with venv first on this platform.')
  const [file,hash] = entry
  console.error('Downloading a private copy of uv for Python setup…')
  const response = await fetch('https://github.com/astral-sh/uv/releases/download/0.10.11/'+file,
    {signal:AbortSignal.timeout(90000)})
  if (!response.ok) throw Error('uv download failed (HTTP '+response.status+')')
  const data = Buffer.from(await response.arrayBuffer())
  if (createHash('sha256').update(data).digest('hex') !== hash) throw Error('uv archive checksum mismatch')
  const archive = join(dir,file)
  writeFileSync(archive,data,{flag:'wx'})
  const member = win ? 'uv.exe' : file.slice(0,-7)+'/uv'
  command('tar',['-xf',archive,'-C',dir,member])
  return join(dir,member)
}
async function install(base,{packages,checks}) {
  const current = managed(base)
  if (!missing(current,checks).length) return current
  mkdirSync(base,{recursive:true,mode:0o700})
  const temp = mkdtempSync(join(base,'setup-'))
  const dir = mkdtempSync(join(base,'env-'))
  const python = pyPath(dir)
  let committed = false
  try {
    const host = systemPython()
    const local = host && /^3\.1[123]\./.test(host.version) && host.path
    const uv = capture('uv',['--version']) ? 'uv' : local ? null : await bootstrap(temp)
    if (uv) {
      const env = {...process.env,UV_PYTHON_INSTALL_DIR:join(base,'runtime'),UV_NO_CONFIG:'1'}
      command(uv,['venv','--no-project','--python',local || '3.12',dir],env)
      command(uv,['pip','install','--only-binary',':all:','--python',python,...packages],env)
    } else {
      command(local,['-I','-m','venv',dir])
      command(python,['-I','-m','pip','--isolated','install','--disable-pip-version-check','--only-binary=:all:',...packages])
    }
    console.error('Checking imports. The first run may take a minute.')
    const checked = inspect(python)
    const failed = missing(checked,checks)
    if (failed.length) throw Error('New environment failed checks for ' + failed.join(', ') + '. Previous setup preserved.')
    // Virtual environments contain absolute paths. Switch only the pointer.
    writeFileSync(join(temp,'current'),basename(dir))
    renameSync(join(temp,'current'),join(base,'current'))
    committed = true
    return checked
  } finally {
    rmSync(temp,{recursive:true,force:true})
    if (!committed) rmSync(dir,{recursive:true,force:true})
  }
}

export async function tools(id,args,cli,skills,previews) {
  const base = join(homedir(),'.'+id,'tools')
  const [cmd,arg,option] = args
  const worker = [skills,join(homedir(),'.agents','skills')].map(dir =>
    join(dir,'model-solids','scripts','replay.py')).find(path=>existsSync(path))
  if (cmd==='replay') {
    if (!worker) throw Error('Install the matching model-solids skill to use replay.')
    const py = managed(base) || systemPython()
    if (!py?.landmarks) throw Error('Replay needs Python 3.11+ and Pillow. Run '+id+' tools install --replay for an isolated setup, then retry. Ordinary modeling works without Python.')
    const child = spawnSync(py.path, ['-I','-B',worker,id,JSON.stringify(cli),...args.slice(1)],
      {stdio:['ignore','inherit','inherit'],windowsHide:true})
    if (child.error) throw child.error
    if (child.status !== 0) process.exitCode = child.status ?? 1
    return
  }
  if (cmd==='tools' && arg==='install' && args.length<=3 && profiles.has(option)) {
    const py = await install(base,profiles.get(option))
    console.log('Verified Python '+py.version+' at '+py.path)
    return
  }
  if (cmd!=='doctor' || !(args.length===1 || args.length===2 && arg==='--json'))
    throw Error('Use '+id+' doctor [--json] or '+id+' tools install [--replay | --vision]')
  const own = managed(base)
  const py = own || systemPython()
  const application = process.platform==='darwin' && '/Applications/Blender.app/Contents/MacOS/Blender'
  const blender = capture('blender',['--version']) || (application ? capture(application,['--version']) : null)
  const checks = Object.fromEntries(Object.keys(groups).map(k=>[k,!!py?.[k]]))
  const encoders = capture('ffmpeg',['-hide_banner','-encoders'])
  const libx264 = /\blibx264\b/.test(encoders || '')
  const ffprobe = !!capture('ffprobe',['-version'])
  const proof = !!worker && checks.landmarks
  const replay = {worker:!!worker, pillow:checks.landmarks, ffmpeg:!!encoders, libx264, ffprobe,
    proof, preview:proof && libx264, high:proof && libx264 && !!blender, sync:proof && !!encoders && ffprobe}
  const report = {node:process.versions.node,python:py?.path??null,version:py?.version??null,
    managed:!!own,checks,blender:blender?.split('\n')[0]||null,ready:Object.values(checks).every(Boolean),replay,files:previews}
  if (arg==='--json') return console.log(JSON.stringify(report))
  console.log(id+'  /  Optional tools\nStandard modeling and exports work without Python.')
  console.log(py ? 'Python '+py.version+'  '+py.path : 'Python 3.11+ unavailable')
  for (const [k,label] of Object.entries(groups)) console.log((checks[k]?'  Ready    ':'  Missing  ')+label)
  console.log(report.blender || 'Blender unavailable · use the built-in preview')
  console.log('Replay · '+(proof ? 'still proofs available' : 'setup needed')+
    (replay.high ? ' · high-quality movie tools found' : replay.preview ? ' · preview movies available' : ''))
  if (!worker) console.log('  Install the matching model-solids skill.')
  if (!replay.pillow) console.log('  Isolated Python and Pillow setup: '+id+' tools install --replay')
  if (!libx264) console.log('  Install FFmpeg with libx264 for MP4 output.')
  if (!ffprobe) console.log('  Install ffprobe to synchronize recorded takes.')
  if (previews) console.log('File previews · '+previews.message)
  if (!report.ready) console.log('Optional setup: '+id+' tools install')
}
