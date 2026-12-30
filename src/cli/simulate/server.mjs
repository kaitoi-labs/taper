// Optional host tool. The existing mechanism command owns parsing, checks and MJCF.
import { spawn, spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { mkdir, mkdtemp, readFile, rename, rm, stat, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { homedir, tmpdir } from 'node:os'
import { createInterface } from 'node:readline/promises'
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

async function confirmInstall() {
  const prompt = createInterface({ input:process.stdin, output:process.stderr })
  try {
    const answer = await prompt.question('Install the optional MuJoCo and Three.js viewer for this user via npm? [y/N] ')
    return /^y(es)?$/i.test(answer.trim())
  } finally { prompt.close() }
}

async function runtime(id, flags, example) {
  let install = flags.has('--install')
  const root = join(homedir(), '.' + id, 'tools')
  const dir = join(root, 'simulate-' + Object.values(packages).join('-'))
  if (!(await installed(dir))) {
    if (!install && example && !flags.has('--no-open') && process.stdin.isTTY && process.stderr.isTTY)
      install = await confirmInstall()
    if (!install) {
      const retry = example ? 'Run ' + id + ' simulate example ' + example + ' --install' : 'Repeat the command with --install'
      throw Error('Missing optional viewer. ' + retry + ' to add MuJoCo and Three.js in ' + dir)
    }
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

// Only offer checked, self-contained designs. The regular example command owns
// the source in both npm packages and standalone native executables.
const demos = new Map([
  ['arm', 'Pick up a block. Run place, then returnHome.'],
  ['gimbal', 'Move two hinges and two slides. Try the target pose.'],
  ['walkman', 'Open the cassette lid. Choose open and press Run.']
])

function listExamples(id) {
  return [id + ' simulate example NAME',
    ...Array.from(demos, ([name, hint]) => '  ' + name.padEnd(10) + hint),
    'Print the editable script with ' + id + ' example NAME.'
  ].join('\n')
}

function run([exe,...prefix], ...args) {
  const result = spawnSync(exe, [...prefix,...args],
    { maxBuffer:128*1024*1024, stdio:['ignore','pipe','inherit'] })
  if (result.error) throw result.error
  if (result.status !== 0 || !result.stdout.length)
    throw Error('Simulation requires a checked mechanism with physical properties and MJCF export.')
  return result.stdout
}

async function snapshot(id, command, input, options, example) {
  const compile = path => run(command, 'mechanism', path, ...options, '--mjcf')
  if (!example) return compile(input)
  // Isolate the bundled design from local files and sibling mechanism descriptions.
  const source = run(command, 'example', example)
  const dir = await mkdtemp(join(tmpdir(), id + '-example-'))
  try {
    const file = join(dir, example + '.' + id)
    await writeFile(file, source, { flag:'wx' })
    return compile(file)
  } finally { await rm(dir, { recursive:true, force:true }) }
}

export async function simulate(id, [input,...args], command, embedded) {
  const flagsHelp = ' [--chord-um N] [--install] [--no-open]'
  const usage = id + ' simulate INPUT [--mechanism FILE]' + flagsHelp + '\n' +
    id + ' simulate example [NAME]' + flagsHelp
  if (input === '--help' && !args.length) {
    console.log(usage + '\nCheck and open a local physics snapshot. --install adds the optional MuJoCo and Three.js runtime once via npm. --no-open prints the URL without launching a browser.\nRun ' + id + ' simulate example to list the demos.')
    return
  }
  if (!input || input.startsWith('-')) throw Error(usage)
  let example
  if (input === 'example') {
    if (!args.length || (args.length === 1 && args[0] === '--help')) {
      console.log(listExamples(id))
      return
    }
    example = args.shift()
    if (!demos.has(example)) throw Error('Unknown simulation example. Choose one of these:\n' + listExamples(id))
  }
  const flags = new Set()
  const options = []
  for (let i=0; i<args.length; i++) {
    const key = args[i]
    if (flags.has(key)) throw Error(usage)
    flags.add(key)
    if (key === '--no-open' || key === '--install') continue
    if (example && key === '--mechanism') throw Error('Bundled examples already include their mechanism.')
    if (!['--mechanism','--chord-um'].includes(key) || !args[i+1] || args[i+1].startsWith('--'))
      throw Error(usage)
    options.push(key,args[++i])
  }
  const xml = await snapshot(id, command, input, options, example)
  const dir = await runtime(id, flags, example)
  return serve(xml, dir, embedded, !flags.has('--no-open'))
}
