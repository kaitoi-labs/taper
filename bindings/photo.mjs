import { open, readFile, realpath, stat, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { existsSync } from 'node:fs'
import { createVision } from './vision.mjs'

async function bounded(path, limit) {
  const invalid = s => !s.isFile() || !s.size || s.size > limit
  let file
  try {
    if (invalid(await stat(path))) throw Error('invalid_input_size')
    file = await open(path, 'r')
    const meta = await file.stat()
    if (invalid(meta)) throw Error('invalid_input_size')
    const bytes = Buffer.alloc(meta.size)
    let pos = 0
    while (pos < bytes.length) {
      const {bytesRead} = await file.read(bytes, pos, bytes.length - pos, pos)
      if (!bytesRead) throw Error('input_changed')
      pos += bytesRead
    }
    if ((await file.stat()).size !== pos) throw Error('input_changed')
    return bytes
  } catch (error) {
    if (error.code) throw Error('unreadable_file')
    throw error
  } finally { await file?.close() }
}

async function save(path, png) {
  const dir = await realpath(dirname(path)).catch(() => null)
  if (dir && existsSync(join(dir, 'manifest.json')) && existsSync(join(dirname(dir), 'HEAD')))
    throw Error('immutable_revision')
  try {
    await writeFile(path, png, {flag:'wx'})
  } catch (error) {
    throw Error(error.syscall === 'write' ? 'write_failed' : 'new_file_required')
  }
}

export async function photo(id, args) {
  if (args.length === 1 && ['--help', '-h'].includes(args[0])) {
    const text = await readFile(new URL('./vision/usage.txt', import.meta.url), 'utf8')
    process.stdout.write(text.replaceAll('{cli}', id))
    return
  }
  let plan, output, i = 0
  function value() {
    const item = args[i++]
    if (!item || item.startsWith('-')) throw Error('usage')
    return item
  }
  const paths = [value()]
  while (i < args.length) {
    const option = args[i++]
    if (option === '--plan' && !plan) plan = value()
    else if (option === '--next' && paths.length === 1) paths.push(value())
    else if (option === '--compare' && paths.length === 1) paths.push(value(), value())
    else if (option === '--output' && !output) output = value()
    else throw Error('usage')
  }
  if (!plan && (paths.length === 3 || output)) throw Error('plan_required')
  const request = plan ? await bounded(plan, 16384) : {version:1, op:paths.length === 2 ? 'track' : 'inspect'}
  const frames = []
  for (const path of paths) frames.push(await bounded(path, 12 * 1024 * 1024))
  const {facts, png} = await createVision()(request, frames)
  if (Boolean(png.length) !== Boolean(output)) throw Error('output_mismatch')
  if (output) await save(output, png)
  console.log(JSON.stringify(facts))
}
