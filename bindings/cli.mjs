#!/usr/bin/env node
import { cp, lstat, readFile, readdir, mkdir, rename, unlink, writeFile } from 'node:fs/promises'
import { createHash, randomUUID } from 'node:crypto'
import { fileURLToPath } from 'node:url'
import { join, resolve } from 'node:path'
import { homedir } from 'node:os'
import { createEngine } from './index.mjs'
const root = fileURLToPath(new URL('.', import.meta.url))
const { name, version, bin } = JSON.parse(await readFile(join(root, 'package.json')))
const [cmd, arg, dest, quality = 'auto', layout = 'assembly', view = 'iso', stepLayout = 'auto'] = process.argv.slice(2)
const id = Object.keys(bin)[0]
const help = `${name} ${version}
  ${id} skill
  ${id} skills install [DIRECTORY|--global]
  ${id} spec [brief]
  ${id} example [name]
  ${id} view INPUT.step NEW.html
  ${id} deliver INPUT NEW_DIRECTORY [auto|1-1000] [assembly|compact|rings|shared] [iso|front|back|left|right|top] [auto|separate|grouped]`
// Check every destination before copying any skill. A repeat installation
// can reuse identical files, but must never replace an agent's local edits.
async function installSkills(target) {
  const global = target === '--global'
  const rootDir = global ? homedir() : process.cwd()
  const directories = target && !global ? [resolve(target)]
    : ['.agents', '.claude', '.kaitoi'].map(dir => join(rootDir, dir, 'skills'))
  const source = join(root, 'skills')
  const pending = []
  const updates = []
  const names = (await readdir(source)).sort()
  for (const slug of names) {
    const from = join(source, slug)
    await readFile(join(from, 'SKILL.md'))
    for (const directory of directories) {
      const to = join(directory, slug)
      const existing = await lstat(to).catch(error => {
        if (error.code !== 'ENOENT') throw error
      })
      if (!existing) pending.push({ from, to, directory })
      else await checkInstalled(from, to, existing, updates)
    }
  }
  for (const { from, to, directory } of pending) {
    await mkdir(directory, { recursive: true })
    await cp(from, to, { recursive: true, force: false, errorOnExist: true })
  }
  for (const { file, bytes, installed, conflict } of updates) {
    const temp = file + '.' + randomUUID()
    await writeFile(temp, bytes, { flag: 'wx' })
    try {
      if (!(await lstat(file)).isFile() || !(await readFile(file)).equals(installed)) throw conflict
      await rename(temp, file)
    } catch (error) {
      await unlink(temp)
      throw error
    }
  }
  for (const directory of directories) console.log(names.join(', ') + ' in ' + directory)
}

async function checkInstalled(from, to, existing, updates) {
  const conflict = new Error('Move the existing skill aside before installing: ' + to)
  if (!existing.isDirectory()) throw conflict
  for (const file of await readdir(from, { recursive: true })) {
    const a = join(from, file), b = join(to, file)
    const local = await lstat(b).catch(() => { throw conflict })
    if ((await lstat(a)).isDirectory()) {
      if (!local.isDirectory()) throw conflict
    } else {
      if (!local.isFile()) throw conflict
      const bytes = await readFile(a)
      const installed = await readFile(b)
      if (bytes.equals(installed)) continue
      // The only bundled skill file changed since 0.1.0. Upgrade the original
      // copy only after every other file at every destination passes preflight.
      if (file !== 'USAGE.md' || createHash('sha256').update(installed).digest('hex')
        !== '67362b63d1dcfeb2ffa7c1d72bdadff059af4b9950a061ae6c34f9f02062411a') throw conflict
      updates.push({ file: b, bytes, installed, conflict })
    }
  }
}

try {
  if (cmd === undefined || cmd === '--help') console.log(help)
  else if (cmd === '--version') console.log(version)
  else if (cmd === 'skill' && !arg) console.log(join(root, 'skills', 'model-solids', 'SKILL.md'))
  else if ((cmd === 'skills' || cmd === 'skill') && arg === 'install' && process.argv.length <= 5
    && (!dest?.startsWith('-') || dest === '--global')) await installSkills(dest)
  else if (cmd === 'spec' && (!arg || arg === 'brief') && !dest)
    process.stdout.write(await readFile(join(root, arg ? 'brief.txt' : 'spec.txt')))
  else if (cmd === 'example' && !dest) {
    const examples = join(root, 'examples')
    const list = (await readdir(examples)).filter(f => f.endsWith('.' + id)).sort()
    if (!arg) console.log(list.map(f => f.split('.')[0]).join('\n'))
    else if (list.includes(`${arg}.${id}`)) process.stdout.write(await readFile(join(examples, `${arg}.${id}`)))
    else throw Error('Unknown example')
  } else if (cmd === 'view' && arg && dest && process.argv.length === 5) {
    const { viewStep } = await import('./view.mjs')
    await viewStep(arg, dest, id[0].toUpperCase() + id.slice(1) + ' ' + version)
    console.log(resolve(dest))
  } else if (cmd === 'deliver' && arg && dest && process.argv.length <= 9) {
    const source = new TextDecoder('utf-8', {fatal: true}).decode(await readFile(arg))
    const build = await createEngine()
    const data = build(source, { chord: quality === 'auto' ? quality : Number(quality), layout, view, stepLayout })
    await mkdir(dest)
    for (const [key, file] of Object.entries({glb:'view.glb', step:'solid.step', stl:'print.stl', ppm:'preview.ppm'}))
      await writeFile(join(dest, file), data[key], {flag: 'wx'})
    console.log(data.message)
  } else throw Error(help)
} catch (error) {
  console.error(error.message)
  process.exitCode = 1
}
