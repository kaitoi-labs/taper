// File selection belongs to the CLI. The WebAssembly module gets text only.
import { lstat, readFile, realpath, stat, writeFile } from 'node:fs/promises'
import { dirname, join, parse } from 'node:path'

async function read(path, optional = false) {
  try {
    const data = await readFile(path)
    return new TextDecoder('utf-8', { fatal:true, ignoreBOM:true }).decode(data)
  } catch (error) {
    if (optional && error.code === 'ENOENT') {
      // A dangling symlink is an invalid companion, not an absent one.
      try { await lstat(path) } catch (e) {
        if (e.code === 'ENOENT') return undefined
        throw e
      }
    }
    throw error
  }
}

async function isFile(path) {
  try { return (await stat(path)).isFile() }
  catch (e) { if (e.code === 'ENOENT') return false; throw e }
}

async function emit(path, text) {
  if (path === undefined) return process.stdout.write(text)
  const dir = await realpath(dirname(path))
  if (await isFile(join(dir, 'manifest.json')) && await isFile(join(dirname(dir), 'HEAD')))
    throw Error('choose a path outside the immutable revision')
  await writeFile(path, text, { flag:'wx' })
}

export async function mechanism(id, [input, ...args], createMechanism) {
  const usage = id + ' mechanism INPUT [--mechanism FILE] [--chord-um N] [--pose NAME | --mjcf] [--output NEW]'
  if (input === '--help') {
    console.log(usage + '\nRead one inline mechanism, a sibling .mechanism.json or an explicit description. Defaults to JSON inspection at 5 µm (range 1–100). Exit 2 means review required. Outputs must be new files.')
    return 0
  }
  if (!input || input.startsWith('--')) throw Error(usage)
  const flags = new Map()
  for (let i = 0; i < args.length; i++) {
    const flag = args[i]
    if (flags.has(flag)) throw Error(usage)
    if (flag === '--mjcf') { flags.set(flag, true); continue }
    const value = args[++i]
    if (!['--pose','--mechanism','--chord-um','--output'].includes(flag) ||
        !value || value.startsWith('--')) throw Error(usage)
    flags.set(flag, value)
  }
  const pose = flags.get('--pose'), mjcf = flags.has('--mjcf')
  if (pose && mjcf) throw Error(usage)
  const raw = flags.get('--chord-um') ?? '5'
  if (!/^[+-]?\d+$/.test(raw)) throw Error(usage)
  const chord = Number(raw)
  if (chord < 1 || chord > 100) throw RangeError('chord must be 1..100 micrometres')
  const source = await read(input)
  const { dir, name } = parse(input)
  const file = flags.get('--mechanism')
  const companion = await read(file ?? join(dir, name + '.mechanism.json'), file === undefined)
  const engine = await createMechanism()
  const options = { chord, companion }, path = flags.get('--output')
  if (pose) await emit(path, engine.pose(source, pose, options))
  else if (mjcf) await emit(path, engine.mjcf(source, options))
  else {
    const { text, status } = engine.inspectRaw(source, options)
    await emit(path, text)
    return status
  }
  return 0
}
