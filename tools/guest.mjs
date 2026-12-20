// Minimal host for a checkout and trusted inputs.
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { createEngine } from '../bindings/index.mjs'
const [binary, script, output, quality = '20', layout = quality === 'auto' ? 'assembly' : 'compact'] = process.argv.slice(2)
if (!output) throw Error('Expected module, script, new output path and optionally quality and layout')
const build = await createEngine(await readFile(binary))
const source = new TextDecoder('utf-8', {fatal:true}).decode(await readFile(script))
const files = build(source, {chord: quality === 'auto' ? 'auto' : Number(quality), layout})
await mkdir(output)
for (const [key, file] of Object.entries({glb:'view.glb', step:'solid.step', stl:'print.stl', ppm:'preview.ppm'}))
  await writeFile(join(output, file), files[key], {flag:'wx'})
console.log(files.message)
