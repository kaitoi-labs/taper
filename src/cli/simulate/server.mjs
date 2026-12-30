// Optional host tool. The existing mechanism command owns parsing, checks and MJCF.
import { spawn, spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { mkdir, mkdtemp, readFile, rename, rm, stat } from 'node:fs/promises'
import { createServer } from 'node:http'
import { homedir } from 'node:os'
import { join } from 'node:path'

const packages = { '@mujoco/mujoco':'4.2.0', three:'0.178.0' }
const dependencies = {
  'mujoco.js':'@mujoco/mujoco/mujoco.js',
  'mujoco.wasm':'@mujoco/mujoco/mujoco.wasm',
  'three.module.min.js':'three/build/three.module.min.js',
  'three.core.min.js':'three/build/three.core.min.js',
  'orbit.mjs':'three/examples/jsm/controls/OrbitControls.js'
}
const files = ['index.html','app.mjs','scene.mjs','placement.mjs','monitor.mjs','physics.mjs','controls.mjs','style.css']

async function installed(dir) {
  try {
    for (const [name,version] of Object.entries(packages)) {
      const manifest = JSON.parse(await readFile(join(dir,'node_modules',name,'package.json'),'utf8'))
      if (manifest.name !== name || manifest.version !== version) return false
    }
    for (const file of Object.values(dependencies))
      if (!(await stat(join(dir,'node_modules',file))).isFile()) return false
    return true
  } catch { return false }
}

async function runtime(id, install) {
  const root = join(homedir(), '.' + id, 'tools')
  const dir = join(root, 'simulate-' + Object.values(packages).join('-'))
  if (!(await installed(dir))) {
    if (!install) throw Error('Missing optional viewer. Repeat the command with --install to add MuJoCo and Three.js in ' + dir)
    await mkdir(root, { recursive:true })
    const tmp = await mkdtemp(join(root, '.simulate-'))
    try {
      // Only constant arguments reach npm. Never install into the design directory.
      const specs = Object.entries(packages).map(([name,version]) => name + '@' + version)
      const result = spawnSync('npm', ['install','--prefix','.','--ignore-scripts','--no-save',
        '--package-lock=false','--no-audit','--no-fund',...specs], {
        cwd:tmp, shell:process.platform === 'win32', stdio:['ignore','inherit','inherit']
      })
      if (result.error || result.status !== 0 || !(await installed(tmp)))
        throw Error('Could not install the optional viewer. Check npm and retry. ' + (result.error?.message ?? ''))
      try { await rename(tmp, dir) }
      catch (err) { if (!(await installed(dir))) throw err }
    } finally {
      await rm(tmp, { recursive:true, force:true })
    }
  }
  return join(dir, 'node_modules')
}

function openBrowser(url) {
  const [cmd,...args] = process.platform === 'darwin' ? ['open'] :
    process.platform === 'win32' ? ['rundll32.exe','url.dll,FileProtocolHandler'] : ['xdg-open']
  const opener = spawn(cmd, [...args,url], { detached:true, stdio:'ignore' })
  const warn = () => console.error('Open the printed address in your browser.')
  opener.on('error', warn)
  opener.on('exit', code => { if (code) warn() })
  opener.unref()
}

async function serve(xml, dir, embedded, open) {
  const prefix = '/' + randomUUID() + '/'
  // The MuJoCo bindings generate JS functions at startup. Limit scripts to the
  // local assets and the single inline import map used by OrbitControls.
  const nonce = randomUUID().replaceAll('-', '')
  const routes = new Map([[prefix+'model.xml', () => xml]])
  for (const file of files) {
    const bytes = embedded ? embedded[file] : await readFile(new URL(file, import.meta.url))
    if (file === 'index.html') {
      const html = bytes.toString().replace('<script type="importmap"', '<script nonce="' + nonce + '" type="importmap"')
      routes.set(prefix, () => html)
    } else routes.set(prefix+file, () => bytes)
  }
  for (const [name,path] of Object.entries(dependencies))
    routes.set(prefix+name, () => readFile(join(dir,path)))

  const server = createServer(async (req,res) => {
    const get = routes.get(req.url)
    if (!get || req.method !== 'GET' || req.headers.host !== '127.0.0.1:' + server.address().port)
      return res.writeHead(404).end()
    const type = req.url.endsWith('.wasm') ? 'application/wasm' :
      req.url.endsWith('.css') ? 'text/css' : req.url.endsWith('js') ? 'text/javascript' :
      req.url.endsWith('.xml') ? 'application/xml' : 'text/html'
    try {
      const body = await get()
      res.writeHead(200, { 'Content-Type':type, 'Cache-Control':'no-store',
        'Referrer-Policy':'no-referrer', 'X-Content-Type-Options':'nosniff',
        'Cross-Origin-Resource-Policy':'same-origin',
        'Content-Security-Policy':"default-src 'self'; script-src 'self' 'unsafe-eval' 'nonce-" + nonce + "'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'"
      }).end(body)
    } catch { res.writeHead(500).end('Viewer file unavailable. Restart the command.') }
  })
  await new Promise((resolve,reject) => {
    server.once('error', reject)
    server.listen(0,'127.0.0.1',resolve)
  })
  const url = 'http://127.0.0.1:' + server.address().port + prefix
  console.log(url + '\nPress Ctrl-C to stop serving this snapshot.')
  if (open) openBrowser(url)
  return server
}

export async function simulate(id, [input,...args], command, embedded) {
  const usage = id + ' simulate INPUT [--mechanism FILE] [--chord-um N] [--install] [--no-open]'
  if (input === '--help' && !args.length) {
    console.log(usage + '\nCheck and open a local physics snapshot. --install adds the optional MuJoCo and Three.js runtime once via npm. --no-open prints the URL without launching a browser.')
    return
  }
  if (!input || input.startsWith('-')) throw Error(usage)
  const flags = new Set()
  const options = []
  for (let i=0; i<args.length; i++) {
    const key = args[i]
    if (flags.has(key)) throw Error(usage)
    flags.add(key)
    if (key === '--no-open' || key === '--install') continue
    if (!['--mechanism','--chord-um'].includes(key) || !args[i+1] || args[i+1].startsWith('--'))
      throw Error(usage)
    options.push(key,args[++i])
  }
  const result = spawnSync(command[0], [...command.slice(1),'mechanism',input,...options,'--mjcf'],
    { maxBuffer:128*1024*1024, stdio:['ignore','pipe','inherit'] })
  if (result.error) throw result.error
  if (result.status !== 0 || !result.stdout.length)
    throw Error('Simulation requires a checked mechanism with physical properties and MJCF export.')
  const dir = await runtime(id, flags.has('--install'))
  return serve(result.stdout, dir, embedded, !flags.has('--no-open'))
}
