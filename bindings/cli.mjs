#!/usr/bin/env node
import { cp, lstat, readFile, readdir, mkdir, rename, unlink, writeFile } from 'node:fs/promises'
import { createHash, randomUUID } from 'node:crypto'
import { fileURLToPath } from 'node:url'
import { join, parse, resolve, sep } from 'node:path'
import { homedir } from 'node:os'
import { createEngine } from './index.mjs'
const root = fileURLToPath(new URL('.', import.meta.url))
const { name, version, bin } = JSON.parse(await readFile(join(root, 'package.json')))
const args = process.argv.slice(2)
let atlas
if (args[0] === 'deliver' && args.length >= 5 && args.at(-2) === '--atlas') {
  atlas = Number(args.pop())
  args.pop()
}
const [cmd, arg, dest, quality = 'auto', layout = 'assembly', view = 'iso', stepLayout = 'auto'] = args
const id = Object.keys(bin)[0]
const help = `${name} ${version}
  ${id} simulate INPUT [--mechanism FILE] [--chord-um N] [--install] [--no-open]
  ${id} simulate example [NAME] [--chord-um N] [--install] [--no-open]
  ${id} mechanism INPUT [--mechanism FILE] [--chord-um N] [--pose NAME | --mjcf] [--output NEW]
  ${id} photo IMAGE [--plan PLAN.json] [--next IMAGE | --compare SAVED CANDIDATE] [--output NEW.png]
  ${id} doctor [--json]
  ${id} tools install [--replay | --vision]
  ${id} files status [--json] | install [PATH] | update [PATH] | uninstall
  ${id} replay REPORT|SCRIPT --output NEW.mp4 [--help]
  ${id} skill
  ${id} skills install [DIRECTORY|--global]
  ${id} spec [brief]
  ${id} example [name]
  ${id} check INPUT [--set name=value ...] [--against BASE] [--expect kind=path ...] [--checks RULES]
    With --set or --against, declare each intended change with --expect or check expects no changes.
  ${id} inspect INPUT [--draft] [--set name=value ...]
  ${id} seats INPUT [--set name=value ...]  Suggest checks for concentric fits.
  ${id} params INPUT  List named dimensions and angles without building solids.
  ${id} save INPUT NEW_FILE.${id} [--set name=value ...]
  ${id} views INPUT NEW_DIRECTORY [iso front top ...] [--draft] [--set name=value ...]  PNGs only. Also back, left, right.
    --draft uses the largest rounding that fits, or opens a bend, where the authored one cannot be built, and lists each change. Deliver needs the authored sizes.
  ${id} view INPUT.step NEW.html
  ${id} deliver INPUT NEW_DIRECTORY [auto|1-1000] [assembly|lightweight|compact|rings|shared] [iso|front|back|left|right|top] [auto|separate|grouped] [--atlas SIZE]`
function reportDraft(changes) {
  if (!changes?.length) return
  for (const change of changes) console.error(change)
  console.error('Draft only. Put these sizes or your own in the script before the final delivery.')
}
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
    await cp(from, to, { recursive: true, force: false, errorOnExist: true,
      filter: path => parse(path).base !== '__pycache__' })
  }
  for (const { file, bytes, installed, conflict } of updates) {
    if (installed === undefined) {
      await writeFile(file, bytes, { flag: 'wx' })
      continue
    }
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

// Only replace byte-for-byte known versions. Preserve local instructions.
const previousFiles = new Map([
  [join('references', 'mechanisms.md'), [
    '3b7a876c9034ae8b8d20c5f5d56c4209e2d4db4ded6cccdf8104abc77f13cb82',
    '684c941cca99be4c40212409cc2f4724e80da6cf673958790395b01612d68704',
    '801c32c532543d4330e7fb2cdef61a44efd72be6ee05051283dcbeae8a66363c',
    'd013cb4cd32561f838a5b86a777133d7bc9c67337d25419930c3d06225f0ccea',
    'a52ce158fd25ade25c4a32d095eff1f00f9b75cea969fa7fba174af0b6c522f9']],
  [join('scripts', 'check_seat.py'), ['932058c7d358b196300c943915c59c5d218033f62c002fb199930edb61a998ed']],
  [join('scripts', 'check-body.mjs'), [
    '7db6da8f58099e244b0dad2f9a8ba6749310b41800ba1ebab1bb57b106b84449',
    '4f01338737817996bbaed91695d444bbe6866a3261c9f925e2584a0223a922ed',
    '545f60feada9d04a80e9f3287728ca29ab16fc50a7a241f70cbc94cd51060d1f', '77d58cab411c0d134f5b69af2937f8e99cc690eb917cad3d2536fa7df4c21111']],
  [join('scripts', 'quality.py'), ['3397e1c80abd1fa9492e5d7dbd2241a52e1d559ab0105688e44a6f2e0c77d0af']],
  [join('scripts', 'replay_views.py'), ['55b374216873537bf19de7d4e6da80b4e2b5d17da0e30b5eafdefca0ea7105e5']],
  [join('scripts', 'replay_film.py'), [
    'f3171fd1c2798b5b51a2469c3593ee291b7285cc0bfc0b9ef57dcb258adbf500',
    'fee333d2c7fe1e0d85ba1713434717392428f71d432dfd07e9185c7fefd8d6d8',
    'abc6c1c857b7891d14371c20e4b4ac6087a1757bde00f1bb8a9815f7dfb77be5','94c8522ff9830d166cebaf5d605c86d6adf7a00e59d5e9efd6f7da516a8566ab',
    '2455816f6bd08acfc7cdcdddb29ad980dc4cd7695fa54e535d872cf172331973']],
  [join('references', 'replay.md'), [
    '7f74c9ee90fe44fd6becc0c59f692d20d4723d05ca3fe76b7f5c3a86bb633ffc','833048521da1514359e13663bf25df10a56d32a85b8ecdd614aa79903311f00d']],
  [join('references', 'materials.md'), [
    '7bd82a5eb97e2866e127ff6b1c8955ec3d03778def463437702f43a0a3c153b8',
    'b2223fa2b85d7e8a5d25d7d167523a948dd2f7247fa0888b1e17af8a58977487',
    '2da324dd7571713fca1eeefcfe92977c54354093df9abe09ecd0c6e1c846f647']],
  [join('tools', 'check_fit.py'), ['7a17cadadefe70cd912cc88a84d0762f22f91482d9eef24d3c8bbd92b40ef9d2']],
  [join('references', 'quality.md'), ['bf063cffcd3c660419fa97fb2df9a406968de98c356350c7d706404f881d2b09']],
  [join('references', 'photo-fit.md'), [
    '3057d33345dbb41c7fed37f2648653b70cd4212da350d72335ad439dbdc3d4c2',
    'b5cb94fe371122de9f15daf8a78a3c4bd6d2812ecc11e224d0b57aa0e23e350d',
    '08a8d89ed3fe6f12cbcf3086903bdf55f7781feae16f119ece023ebf36b7818e',
    '659122477e48997a93d35aa2ecfaa33c2f41cb04b1281d9303fd8a0365ad4ba0',
    '295f408c1887468a3a44a56efd556f2a0af6375a688ce39bdb781f1bd895e5bc',
    '5c81562c5dde6115c17c0185422a43ca1d3b43d083b5cef2ddd29d24d3b3140d',
    'a3c2f6930942a7425b24ace721991157c88d6435bb6268c7a8c9ef21ba437531',
    '42c58a913fe6c97cb63f1aafb7b74e0742c6cc66f4e10a9e5703bde1128997ed',
    'c4342e13a0566d0296db8d42c68dd09e35be1c31b22652c55fa8d8cbc2da1884',
    '986a162e0c63b533bc0c10d264ea614303426e827f43a55445fe58bbbcc35057',
    'bfb6f6a4a7b6fdfe4a3fe30865360d37d66a8a20aff8c736bec020740f072d12',
    '49ccb767828c318a44b435398d9e4a87ab84e410419de0ef79d3afde55cc4cec']],
  [join('scripts', 'render_glb.py'), [
    'c4dfeda3b41650ece18a6c6ba57889abc16a1f19c4205f0fa273b9624e1643f7',
    '708599222d267f8ca3ca2f54b9fe24fda93e239f813c4d2f0d4859f5a5b181b1']],
  [join('scripts', 'replay.py'), [
    'eca21ac0d53bf126a0be1ea3a989f2757d16f690ee68e0362538e2c85b781972',
    '5ea91c215f4ae37c6c5700b995624efc8a35216924c5b3a4e9273ff651764623',
    '73d1195b519e50cc4802ef6174e15f2efdf43c1baa8b624abc93881a3d11d8a6']],
  [join('scripts', 'visibility.py'), ['8919ee97ba668154ebf82b79d5f6353e23564f632267bdcf05b68e680babfc63']],
  [join('scripts', 'assembly.py'), ['031f41c620b9cd4810bd4e0fb11f3dd07f3bfd439cf3c9f0173338c21475c5c1']],
  [join('references', 'preview.md'), [
    'f0c1e1c062e625ad2b33b2b762a7e10c37904410e8289c9a25c4ee2ec0a0d6c8',
    '72182bf3a9783f6df9e6395478be220c725f277c16ec2b2ddd029e067eb30082',
    '3559156732573e49877920344f080f89c8097473d6230e900621d85e45aca1c6']],
  [join('references', 'delivery.md'), [
    '7b4e8dc3dd81857ee110559e6da54fd40b37abadb35c03b1dd23e4a062a9d53b',
    '378b5f883ee7ac5cbfd5a6dfb3800bf6e3f86a77b5bb3e0a1a76ec36726845c3',
    '2244b0d239f15a1ab34a50266ada06f56c3cc0b316e698beff2f57e27badcbd7',
    '3b93ee16b6b29e562aed424a9e4cf2ff7ffd837f09490332e95ab5bde03ef2f4',
    '97ec3d241197962ed1c43e7725f95202c65d7c1fb98c3d1bc385632fa4af7475',
    'b3d292df462473dc536f8ef3670e4a22ec3e434c3ff0d96f605fc5e1ad0f8652']],
  [join('references', 'shapes.md'), [
    '2d94fa8d6a6f7b81082441fc10ced949d9c66bea085a16552230a613471891a7',
    'c24498cf792f378b3fdb19efaae81e108bacc7a04938ca747ba78f831d5c738c',
    '15bb7152d5ca9110242bf9ca5b64bd09cf1d9b44f5054a70d2688fcd3889c44e',
    'd5b4673e530bafd3b3468157eb8411e7972c950ff9129ba93bae9524c409bd1b',
    'e99a4daf8411619d00618446c083fee5d8953e9246c91bf0c4fda95d4bdfe874']],
  [join('references', 'catalog.md'), [
    'ad07afa46f7d34d869d040fd1fd64eb844ea34b63c1168ebe1ab5533345776c4',
    '3457e03594de109373f449f9c9e1045c57e38722f57fea214bd6455d5882d37d']],
  [join('references', 'construction.md'), ['e7fc7a8f5bf7fbca297bcfcc221d89d09cf475385d5250e58112d041f6aae5ff']],
  [join('references', 'workflow.md'), [
    'd31cdb36b840d67c529f85e3612851a84aa14e62774fd8f9c434489ad2ef0c8b',
    'b85d9d278a9ca80af717f4d3bb8783bc19efe88c9ecf85b4d505824d567e8764',
  ]],
  [join('scripts', 'report.mjs'), [
    '4d8245af036b58abfcd2ea4fe218c1e1260eb8e8084f930ba0c8cf93ca2a50fc',
    'bacc5437e8ef68b5bddaa1fa81fe2b7ea66a8d79db87caa6f3699e05091079ad',
    'adc8c468d7b988cc23c695cd5c4fe5cafc4c215db274c3f855b28481a55db37e', '27c7caea115408d134aea65444c4a52e243045db55b61582d3cdbabb889834a8',
    '928ae3d209c14c03a2a3baa7d206e3b56199ba6970560814d726252f46a9ca94']],
  [join('scripts', 'depth.py'), ['da0fd3fc6c449980effd0fe8b3bae01da0c6c3018c8a9b2b4b6909752870f7d9']],
  ['USAGE.md', [
    '13b3df58714436fe56c479d10e58f73aab665484a45d38702e794da0c1552e7e','ccce3e0998fe865834d8d03e7645009b3d30ef820ebfd5e307aff7995ba89e5a', '4af8ae64db64d95631d7035847337e793ea1370dcd3b45babdd69f3b70d5f883', '9edfe281df199f9f4a304d526bcc7d40e80805668f36cb0679ff480bbf1769ab', 'e7411cb9899ba4dc33e0c4a0bc29cda1810e9a51003ea756be37246cbcc09633', '67362b63d1dcfeb2ffa7c1d72bdadff059af4b9950a061ae6c34f9f02062411a']],
  ['SKILL.md', [
    '3c7695b3c553abc0c523b4812fe5f17d0825f7f312a107f47947f6fc5ae0d906',
    'e6143f9c02f0bb940538c9523921bf99af2805ee4966a14d559487a7a26b55b0',
    'cb450c310a7caf12c92d97d53e2ad170d2c98817cb9962ba4957ade9f73b78a5',
    '16306a974af218e0687f8f2cd260409c4b8c850de2abdef23958bc24b065c796',
    '061546baec6a48aa6fbdfec360d34c9febea311037fdea6a04566d12dced6f6f',
    'dc992dbe5df545a1de78bdf53fd43de5db8436f21e07f9d0d8598b962538e3d7',
    '06c332599e7189b3b4778515d86acd470546848f276f78845c1e656d01b0ae67',
    'f009754a17fa0b9b1183e6a53076035ac53fc59aae30b5869e8dccc681282945',
    'aeded00f00a78dea2e5264aacb101c59b6e7de5edb7b3df0f7c298a1e5fef8d4',
    'acc89b3d76fd8ce7b8181f52da91155936749d9eb8f7185187d450fe9940717b',
    '61b433f384054d9e02b3391684c84bab613ba0a45844ff8d92bce77e6b4c074e',
    'f7233a7761563a06f606ae3de5bfcc1bd81366bcee53d245d005337bb5a79a83',
    '04bd402bea5e12c6417015159d2eddc217a5feeebb5d55d532231640a0b3380a',
    '35676a4349b89e499ba9737035472cc72911778d477d3693a070214d9c5fabf7',
    'acdaf4ffaff92a7814877ae24fc87153861d80b92e81dc78c0d627391e076034',
    'b4beeb0a07019d650b4c7dfea06b45f5c95f7b7a4351791ecc7b044c60b987fe',
    'e40ae4defb0f99fa3f25b3a329ac8e0352bba847863c234e271d7df47fed57fa',
    '0b82dd2c3a74fbfc4400b4caccd1bfdaaaa3064461eb7f78e6cff2246b823a22',
    '4aaffb62ae7a82036dfd3ece4f87b015f7de777993615d0e5244c4c25ea42b98','5b5924ba799a5fb466cb06d0d53ecbf501c0ff0e8b9196f5e11f13a587a253bb',
    '5a12d610a2d33b21f39622a42c6fd12b4683e4dfc5bd4ae6f934e79a06145c58',
    'ece9673844bda4b52c99a80b7ac188b8769f1b3f796714f43207d7bebf8129c2',
    '85b68f639df523f478c4a5f77a6859dba5c930c572ecda1ef2b616226fd3fa14',
    '8bf44d70550aeac7d42d845944c6ef16cbe0d7dd82c92d52021192890b85f3de'
  ]]
])

async function checkInstalled(from, to, existing, updates) {
  const conflict = new Error('Move the existing skill aside before installing: ' + to)
  if (!existing.isDirectory()) throw conflict
  // Blender may have imported helpers from the bundle on a previous render.
  const files = new Set((await readdir(from, { recursive: true }))
    .filter(file => !file.split(sep).includes('__pycache__')))
  for (const file of files) {
    const a = join(from, file), b = join(to, file)
    const local = await lstat(b).catch(error => {
      if (error.code !== 'ENOENT') throw conflict
      // Add new bundled files without silently restoring arbitrary deleted files.
      if ([join('scripts', 'contours.py'), join('scripts', 'finishes.py'), join('scripts', 'quality.py'),
        join('references', 'materials.md'), join('references', 'quality.md'),
        join('references', 'catalog.md'), join('references', 'construction.md'),
        join('references', 'inspection.md'), join('references', 'workflow.md'),
        join('references', 'mechanisms.md'),
        join('scripts', 'replay.py'), join('scripts', 'replay_film.py'), join('scripts', 'replay_views.py'),
        join('scripts', 'replay_cache.py'), join('scripts', 'replay_glb.py'), join('scripts', 'replay_recipe.py'),
        join('scripts', 'replay_step.py'), join('scripts', 'replay_voice.py'), join('scripts', 'replay_sync.py'),
        join('scripts', 'swatch.py'), join('scripts', 'check-body.mjs'), join('scripts', 'check_seat.py'),
        join('references', 'replay.md'), join('scripts', 'report.mjs'), join('scripts', 'recover.py'), join('scripts', 'trace_mark.py'),
        join('references', 'photo-fit.md'), join('examples', 'parting.' + id),
        join('examples', 'sculpt.' + id), join('examples', 'keycap.' + id),
        join('examples', 'arm.' + id), join('examples', 'gimbal.' + id),
        join('examples', 'walkman.' + id)].includes(file)) return
      const { dir, name, ext } = parse(file)
      if (dir !== 'examples' || !['.md', '.' + id].includes(ext)
        || !files.has(join(dir, name + (ext === '.md' ? '.' + id : '.md')))) throw conflict
    })
    if (!local) {
      updates.push({ file: b, bytes: await readFile(a) })
      continue
    }
    if ((await lstat(a)).isDirectory()) {
      if (!local.isDirectory()) throw conflict
    } else {
      if (!local.isFile()) throw conflict
      const bytes = await readFile(a)
      const installed = await readFile(b)
      if (bytes.equals(installed)) continue
      if (!previousFiles.get(file)?.includes(createHash('sha256').update(installed).digest('hex'))) throw conflict
      updates.push({ file: b, bytes, installed, conflict })
    }
  }
}

try {
  if (cmd === undefined || cmd === '--help') console.log(help)
  else if (cmd === '--version') console.log(version)
  else if (cmd === 'simulate') {
    const { simulate } = await import('./src/cli/simulate/server.mjs')
    await simulate(id, args.slice(1), [process.execPath, process.argv[1]])
  }
  else if (cmd === 'mechanism') {
    const { mechanism } = await import('./src/cli/mechanism.mjs')
    const { createMechanism } = await import('./mechanism.mjs')
    process.exitCode = await mechanism(id, args.slice(1), createMechanism)
  }
  else if (cmd === 'photo') {
    const { photo } = await import('./photo.mjs')
    await photo(id, args.slice(1))
  }
  else if (['files','doctor','tools','replay'].includes(cmd)) {
    const { files, fileStatus } = await import('./src/cli/files.mjs')
    const manifest = JSON.parse(await readFile(join(root,'src/cli/previews.json')))
    if (cmd === 'files') await files(id, args.slice(1), version, manifest)
    else {
      const { tools } = await import('./src/cli/tools.mjs')
      await tools(id, args, [process.execPath, process.argv[1]], join(root, 'skills'),
        cmd === 'doctor' ? fileStatus(id, version, manifest) : null)
    }
  } else if (cmd === 'skill' && !arg) console.log(join(root, 'skills', 'model-solids', 'SKILL.md'))
  else if ((cmd === 'skills' || cmd === 'skill') && arg === 'install' && process.argv.length <= 5
    && (!dest?.startsWith('-') || dest === '--global')) await installSkills(dest)
  else if (cmd === 'spec' && (!arg || arg === 'brief') && !dest)
    process.stdout.write(await readFile(join(root, arg ? 'brief.txt' : 'spec.txt')))
  else if (cmd === 'example' && !dest) {
    const examples = join(root, 'examples')
    const list = (await readdir(examples, { withFileTypes: true }))
      .filter(f => f.isFile() && parse(f.name).ext === '.' + id)
      .map(f => f.name).sort()
    if (!arg) console.log(list.map(f => parse(f).name).join('\n'))
    else if (list.includes(`${arg}.${id}`)) process.stdout.write(await readFile(join(examples, `${arg}.${id}`)))
    else throw Error('Unknown example')
  } else if (['check', 'inspect', 'seats'].includes(cmd) && arg) {
    const load = async file => new TextDecoder('utf-8', {fatal: true}).decode(await readFile(file))
    const opts = {set: [], expect: []}
    for (let i = 4; i < process.argv.length; i += 2) {
      if (cmd === 'inspect' && process.argv[i] === '--draft' && !opts.draft) {
        opts.draft = true
        i -= 1
        continue
      }
      const flag = process.argv[i], value = process.argv[i+1]
      if (!value) throw Error('Missing value for ' + flag)
      if (flag === '--set') opts.set.push(value)
      else if (cmd === 'check' && flag === '--expect') opts.expect.push(value)
      else if (cmd === 'check' && (flag === '--against' || flag === '--checks') && !(flag.slice(2) in opts))
        opts[flag.slice(2)] = await load(value)
      else throw Error('Invalid or duplicate option ' + flag)
    }
    const engine = await createEngine()
    const report = engine[cmd](await load(arg), opts)
    if (opts.draft) reportDraft(report.draft)
    if (report.changes === null) console.error('The script without --set has no draft to compare, so changes are unknown.')
    if (cmd === 'seats') process.stdout.write(report)
    else console.log(JSON.stringify(report))
    if (cmd === 'check' && !report.ok) {
      if (!opts.expect.length) console.error('change scope mismatch: expected no changes. Use --expect kind=path for each intended change, or inspect to review the model.')
      process.exitCode = 1
    }
  } else if (cmd === 'params' && arg && args.length === 2) {
    const source = new TextDecoder('utf-8', {fatal:true}).decode(await readFile(arg))
    console.log(JSON.stringify((await createEngine()).params(source)))
  } else if ((cmd === 'views' || cmd === 'save') && arg && dest) {
    const set = [], cameras = []
    let draft = false
    for (let i = 3; i < args.length; ++i) {
      if (args[i] === '--set') {
        if (!args[++i]) throw Error('Missing value for --set')
        set.push(args[i])
      } else if (cmd === 'views' && args[i] === '--draft' && !draft) draft = true
      else if (cmd === 'views') cameras.push(args[i])
      else throw Error('Unknown save option ' + args[i])
    }
    const original = new TextDecoder('utf-8', {fatal:true}).decode(await readFile(arg))
    const engine = await createEngine()
    const source = set.length ? engine.edit(original, set) : original
    if (cmd === 'save') {
      if (!['.' + id, '.model'].includes(parse(dest).ext.toLowerCase()))
        throw Error('Save requires a .' + id + ' script path')
      // Resolve both revisions before writing. A change report can include
      // unexpected parts when the caller hasn't provided an expectation list.
      engine.check(original, { set })
      await writeFile(dest, source, {flag: 'wx'})
      console.log(dest)
    } else {
      const selected = cameras.length ? cameras : undefined
      const { images, draft: changes } = draft ? engine.draft(source, selected) : { images: engine.views(source, selected) }
      reportDraft(changes)
      await mkdir(dest)
      for (const [view, png] of Object.entries(images).sort(([a],[b]) => a.localeCompare(b))) {
        const file = join(dest, view + '.png')
        await writeFile(file, png, {flag: 'wx'})
        console.log(file)
      }
    }
  } else if (cmd === 'view' && arg && dest && process.argv.length === 5) {
    const { viewStep } = await import('./view.mjs')
    await viewStep(arg, dest, id[0].toUpperCase() + id.slice(1) + ' ' + version)
    console.log(resolve(dest))
  } else if (cmd === '_replay_display' && arg && dest && args.length === 3) {
    const source = new TextDecoder('utf-8', {fatal:true}).decode(await readFile(arg))
    const engine = await createEngine()
    await writeFile(dest, engine.display(source).glb, { flag: 'wx' })
  } else if (cmd === 'deliver' && arg && dest && args.length <= 7) {
    const source = new TextDecoder('utf-8', {fatal: true}).decode(await readFile(arg))
    const build = await createEngine()
    const data = build(source, { atlas, chord: quality === 'auto' ? quality : Number(quality), layout, view, stepLayout })
    await mkdir(dest)
    for (const [key, file] of Object.entries({glb:'view.glb', step:'solid.step', stl:'print.stl', ppm:'preview.ppm'}))
      await writeFile(join(dest, file), data[key], {flag: 'wx'})
    console.log(data.message)
  } else throw Error(help)
} catch (error) {
  if (cmd === 'photo') {
    const code = error instanceof WebAssembly.RuntimeError ? 'vision_resource_limit' : error.message
    console.error(JSON.stringify({version:1, error:code, help:id + ' photo --help'}))
    process.exitCode = 2
  } else {
    console.error(error.message)
    process.exitCode = 1
  }
}
