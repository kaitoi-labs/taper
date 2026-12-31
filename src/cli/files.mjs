// Optional desktop integration. npm install never executes this module.
import { execFileSync } from 'node:child_process'
import * as crypto from 'node:crypto'
import * as fs from 'node:fs'
import * as os from 'node:os'
import * as path from 'node:path'

function run(command, args, env = process.env) {
  return execFileSync(command, args, {encoding:'utf8', windowsHide:true, timeout:30000, env,
    stdio:['ignore','pipe','pipe']}).trim()
}

const sha256 = () => crypto.createHash('sha256')
const digestPattern = /^[a-f0-9]{64}$/
const mac = process.platform === 'darwin'
const ls = '/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'
const plugins = {Thumbnail:'thumbnail',ScriptPreview:'preview'}
const plugin = (app,name) => path.join(app,'Contents','PlugIns',name+'.appex')
const plist = (app,key) => run('/usr/bin/plutil',['-extract',key,'raw',path.join(app,'Contents','Info.plist')])

// Explorer loads the DLL in-process. Match both the host and the PE machine
// type before registering anything, including for trusted offline builds.
const windowsMachine = {x64:0x8664,arm64:0xaa64}
function windowsHost() {
  // Under x64 emulation even os.machine() can report x86_64 on Windows on Arm.
  // The system environment in HKLM describes the native shell, unlike process.env.
  if (/^(arm64|aarch64)$/i.test(os.machine())) return 'ARM64'
  try {
    const value = run(path.join(process.env.SystemRoot,'System32','reg.exe'),
      ['query','HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment','/v','PROCESSOR_ARCHITECTURE'])
    const match = value.match(/\bPROCESSOR_ARCHITECTURE\s+REG_SZ\s+(\S+)/i)
    if (match) return match[1]
  } catch { /* Never install an x64 handler based on an emulated CPU alone. */ }
  throw Error('Cannot confirm the native Windows architecture for '+process.arch+' Node.js '+process.version+
    '. Check access to reg.exe and the system PROCESSOR_ARCHITECTURE value. Modeling and exports still work.')
}

function checkHost() {
  if (mac && ['arm64','x64'].includes(process.arch) && parseInt(os.release()) >= 22) return
  if (process.platform === 'win32') {
    const machine = windowsHost()
    const arch = /^(arm64|aarch64)$/i.test(machine) ? 'arm64' : /^(x86_64|amd64|x64)$/i.test(machine) ? 'x64' : null
    const label = arch==='arm64' ? 'ARM64' : arch || machine
    const detected = 'Detected Windows '+label+' with '+process.arch+' Node.js '+process.version+'. '
    if (!arch) throw Error(detected+'Explorer previews require Windows x64 or ARM64. Modeling and exports still work.')
    if (process.arch !== arch)
      throw Error(detected+'Install '+label+' Node.js 20.11 or newer, reopen the terminal and retry. Explorer needs a native preview DLL.')
    return
  }
  throw Error('Detected '+process.platform+' '+os.machine()+' with '+process.arch+' Node.js '+process.version+
    '. Desktop previews require macOS 13+ or Windows x64 or ARM64. Modeling and exports still work.')
}

export function previewAsset(id) {
  checkHost()
  return id+'-preview-'+(mac ? 'macos-universal.zip' : 'windows-'+process.arch+'.dll')
}

function context(id, version, manifest) {
  const asset = previewAsset(id)
  const title = id[0].toUpperCase() + id.slice(1) + ' Preview'
  const home = mac ? path.join(os.homedir(),'Applications') : process.env.LOCALAPPDATA
  if (!home || !path.isAbsolute(home)) throw Error('Cannot locate the user application directory.')
  const folder = path.join(home,title)
  const name = mac ? title+'.app' : 'Preview.dll'
  const pin = manifest.version === version && (mac ? manifest.macos : manifest.windows?.[process.arch])
  const available = !!(pin && digestPattern.test(pin.sha256) && (mac ?
    /^[A-Z0-9]{10}$/.test(pin.teamId) : digestPattern.test(pin.certificateSha256)))
  return {id,version,title,home,folder,name,app:path.join(folder,name),asset,pin,available}
}

// Preserve the original fingerprint format so previously installed developer
// builds remain manageable. Do not follow symlinks or remove extra files.
function fingerprint(file, hash = sha256()) {
  const stat = fs.lstatSync(file)
  if (stat.isDirectory()) {
    hash.update('[')
    for (const name of fs.readdirSync(file).sort()) {
      hash.update(JSON.stringify(name))
      fingerprint(path.join(file,name),hash)
    }
    return hash.update(']')
  }
  if (!stat.isFile()) throw Error('Unexpected file in preview installation')
  return hash.update('file:' + stat.size + ':').update(fs.readFileSync(file))
}

function installed({folder,app}) {
  const stat = fs.lstatSync(folder,{throwIfNoEntry:false})
  if (!stat) return null
  const error = Error('Unrecognized or modified installation. Preserving '+folder)
  if (!stat.isDirectory() || fs.readdirSync(folder).length !== 2) throw error
  const legacy = fs.existsSync(path.join(folder,'installed.sha256'))
  const file = path.join(folder,legacy ? 'installed.sha256' : 'installed.json')
  try {
    if (!fs.lstatSync(file).isFile()) throw error
    const data = fs.readFileSync(file,'utf8')
    const record = legacy ? {digest:data, version:mac ? plist(app,'CFBundleShortVersionString') : null} : JSON.parse(data)
    if (fingerprint(app).digest('hex') !== record.digest) throw error
    return record
  } catch { throw error }
}

// -A also lists superseded versions. Only use that inventory for removal.
function macEntries(id,kind,all=false) {
  const entries = run('/usr/bin/pluginkit',['-m',all?'-Av':'-v','-i','io.kaitoi.'+id+'.preview.'+kind])
  return entries.split('\n').filter(line=>line.includes('\t')).map(line=>({
    path:line.slice(line.lastIndexOf('\t')+1).trimEnd(),
    disabled:line.trimStart().startsWith('-')
  }))
}

function macRegistration({id,app}, action) {
  const providers = {}
  for (const [name,kind] of Object.entries(plugins)) {
    const bundle = plugin(app,name)
    if (action === 'remove') {
      try { run('/usr/bin/pluginkit',['-r',bundle]) }
      catch (error) {
        // Launch Services can already have removed this particular bundle.
        if (macEntries(id,kind,true).some(row=>row.path===bundle)) throw error
      }
    } else if (action === 'add') {
      run('/usr/bin/pluginkit',['-a',bundle])
    } else {
      const entries = macEntries(id,kind)
      const match = entries.find(row=>row.path===bundle)
      if (action === 'repair' && !match && !entries.some(row=>row.disabled)) {
        run('/usr/bin/pluginkit',['-a',bundle])
      }
      const selected = match ?? entries[0]
      providers[kind] = {path:selected?.path??null,registered:!!match,disabled:!!selected?.disabled}
    }
  }
  if (action === 'status') {
    const rows = Object.values(providers)
    return {registered:rows.every(r=>r.registered),disabled:rows.some(r=>r.disabled),providers}
  }
  if (action === 'remove') run(ls,['-u',app])
}

function powershell(script,env) {
  // A parent running PowerShell 7 can pass modules incompatible with Windows PowerShell.
  const setup = "$ErrorActionPreference='Stop'\n" + '$env:PSModulePath="$PSHOME\\Modules"\n'
  return run(path.join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),
    ['-NoProfile','-NonInteractive','-EncodedCommand', Buffer.from(setup+script,'utf16le').toString('base64')],
    {...process.env,...env})
}

// Only change the current user's preview values. Never set a default editor.
function windowsRegistration({id,title,app}, action) {
  const clsid = '{5EC2215E-E443-465A-9C88-A7909258D83C}'
  const key = 'Software\\Classes\\'
  const cls = key + 'CLSID\\' + clsid
  const ext = key + '.' + id + '\\shellex\\'
  const values = [
    [cls, '', title],
    [cls, 'AppID', '{6d2b5079-2f0b-48dd-ab7f-97cec514d30b}'],
    [cls + '\\InprocServer32', '', app],
    [cls + '\\InprocServer32', 'ThreadingModel', 'Apartment'],
    ['Software\\Microsoft\\Windows\\CurrentVersion\\PreviewHandlers', clsid, title],
    [ext + '{8895b1c6-b41f-4c1c-a562-0d564250836f}', '', clsid],
    [ext + '{e357fccd-a995-4576-b01f-234630154e96}', '', clsid]
  ]
  // Check every value before writing. Restore just our own changes on failure.
  const script = [
    '$rows=ConvertFrom-Json $env:VIEWER_VALUES',
    '$user=[Microsoft.Win32.Registry]::CurrentUser',
    '$machine=[Microsoft.Win32.Registry]::LocalMachine',
    '$op=$env:VIEWER_ACTION',
    '$pending=@()',
    'foreach($r in $rows){',
    ' $v=$null; $k=$user.OpenSubKey($r[0])',
    ' if($k){try{$v=$k.GetValue($r[1])}finally{$k.Dispose()}}',
    ' if($op -eq "status"){if($v -ne $r[2]){return "missing"}}',
    ' elseif($op -eq "remove"){if($v -eq $r[2]){$pending+=,$r}}',
    ' elseif($null -eq $v){',
    '  $k=$machine.OpenSubKey($r[0]); if($k){try{',
    '   if($null -ne $k.GetValue($r[1])){throw "Machine-wide preview registration already exists"}',
    '  }finally{$k.Dispose()}}',
    '  $pending+=,$r',
    ' }',
    ' elseif($op -ne "repair" -or $v -ne $r[2]){throw "Preview registration already exists"}',
    '}',
    'if($op -eq "status"){return "registered"}',
    '$undo=@()',
    'try{foreach($r in $pending){',
    ' $k=$user.CreateSubKey($r[0]); try{',
    '  if($op -eq "remove"){if($k.GetValue($r[1]) -ne $r[2]){continue};$k.DeleteValue($r[1])}',
    '  else{if($null -ne $k.GetValue($r[1])){throw "Registration changed"};$k.SetValue($r[1],$r[2])}',
    '  $undo+=,$r',
    ' }finally{$k.Dispose()}',
    '}}catch{foreach($r in $undo){',
    ' $k=$user.OpenSubKey($r[0],$true); try{',
    '  if($op -eq "remove"){if($null -eq $k.GetValue($r[1])){$k.SetValue($r[1],$r[2])}}',
    '  elseif($k.GetValue($r[1]) -eq $r[2]){$k.DeleteValue($r[1],$false)}',
    ' }finally{$k.Dispose()}',
    '};throw}'
  ].join('\n')
  const result = powershell(script,{VIEWER_ACTION:action,VIEWER_VALUES:JSON.stringify(values)})
  if (action === 'status') return {registered:result==='registered',disabled:false}
}

function registration(ctx,action) {
  if (!mac) return windowsRegistration(ctx,action)
  if (action === 'add') run(ls,['-f',ctx.app])
  return macRegistration(ctx,action)
}

const guidance = mac ? 'Enable Quick Look extensions in System Settings as needed. Select a script in Finder and press Space.' :
  'Reopen File Explorer and enable the preview pane (Alt+P).'
const unavailable = ctx => 'No signed preview download configured for '+ctx.id+' '+ctx.version+
  ' ('+ctx.asset+'). Use a release with preview assets or supply a trusted local build.'

function status(ctx,record) {
  const {id,app,version,available,pin} = ctx
  const info = {supported:true,available,cliVersion:version,installed:!!record,version:record?.version??null,
    source:record ? record.assetSha256 ? 'release' : 'local' : null,registered:null,current:null}
  if (!record) return {...info,message:'Desktop previews are not installed. '+(available ? 'Run '+id+' files install.' : unavailable(ctx))}
  info.path = app
  if (available) info.current = record.version===version && record.assetSha256===pin.sha256
  try { Object.assign(info,registration(ctx,'status')) } catch { /* Host may block registration queries. */ }
  const stale = Object.entries(info.providers??{}).filter(([,r])=>r.path&&!r.registered)
  const state = stale.length ? 'Quick Look selected another copy for '+stale.map(([name,r])=>name+' ('+r.path+')').join(', ')+'.' :
    info.disabled ? 'Quick Look disabled.' : info.registered===null ? 'Registration unknown.' :
    info.registered ? 'Registered.' : 'Registration missing.'
  const update = available && !info.disabled && (info.current===false || info.registered===false)
  info.message = (info.source==='local' ? 'Local build' : 'Release')+(info.version ? ' '+info.version : '')+' at '+app+'. '+state+
    (update ? ' Run '+id+' files update.' : info.registered && !info.disabled ? '' : ' '+guidance)
  return info
}

// Read-only, including when called by doctor. No network or implicit repair.
export function fileStatus(id, version, manifest) {
  let ctx
  try {
    ctx = context(id,version,manifest)
    return status(ctx,installed(ctx))
  } catch (error) {
    return {supported:!!ctx,available:!!ctx?.available,cliVersion:version,installed:null,
      version:null,registered:null,current:null,source:null,message:error.message}
  }
}

async function download(ctx,folder) {
  const {id,version,asset,pin} = ctx
  const url = 'https://github.com/kaitoi-labs/'+id+'/releases/download/v'+version+'/'+asset
  console.error('Downloading '+asset+' for '+id+' '+version+'…')
  let response
  try {
    response = await fetch(url,{signal:AbortSignal.timeout(90000)})
  } catch (e) { throw Error('Preview download failed: '+e.message) }
  if (!response.ok || !response.body) throw Error('Preview download failed (HTTP '+response.status+').')
  const file = path.join(folder,asset)
  const hash = sha256()
  let size = 0
  const out = fs.openSync(file,'wx')
  try {
    for await (const bytes of response.body) {
      size += bytes.length
      if (size>64*1024*1024) throw Error('Preview download exceeds 64 MiB.')
      hash.update(bytes)
      fs.writeFileSync(out,bytes)
    }
  } finally { fs.closeSync(out) }
  if (hash.digest('hex') !== pin.sha256) throw Error('Preview checksum mismatch. Installation cancelled.')
  return file
}

export function validateViewer(target,ctx,pin) {
  if (mac) {
    const bundle = 'io.kaitoi.'+ctx.id+'.preview'
    if (plist(target,'CFBundleIdentifier') !== bundle) throw Error('Unexpected application ID')
    const version = plist(target,'CFBundleShortVersionString')
    for (const [name,kind] of Object.entries(plugins)) {
      const ext = plugin(target,name)
      if (plist(ext,'CFBundleIdentifier')!==bundle+'.'+kind || plist(ext,'CFBundleShortVersionString')!==version)
        throw Error('Unexpected Quick Look extension')
    }
    run('/usr/bin/codesign',['--verify','--deep','--strict','--all-architectures',target])
    if (pin) {
      if (version!==ctx.version) throw Error('Unexpected preview version')
      const requirement = 'anchor apple generic and certificate leaf[subject.OU] = "'+pin.teamId+
        '" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists'
      for (const item of [target,...Object.keys(plugins).map(name=>plugin(target,name))])
        run('/usr/bin/codesign',['--verify','--all-architectures','-R='+requirement,item])
      run('/usr/sbin/spctl',['--assess','--type','execute',target])
    }
    return version
  }
  checkHost()
  const data = fs.readFileSync(target)
  const offset = data.length>=64 ? data.readUInt32LE(60) : data.length
  if (offset+24>data.length || data.readUInt16LE()!==0x5a4d || data.readUInt32LE(offset)!==0x4550 ||
      data.readUInt16LE(offset+4)!==windowsMachine[process.arch] || !(data.readUInt16LE(offset+22)&0x2000) ||
      !data.includes('DllGetClassObject') || !data.includes('DllCanUnloadNow'))
    throw Error('Expected the Windows '+process.arch+' preview DLL. Check the file and its architecture.')
  if (!pin) return null
  const signer = powershell([
    '$s=Get-AuthenticodeSignature -LiteralPath $env:VIEWER_DLL',
    'if($s.Status -ne "Valid" -or $s.SignatureType -ne "Authenticode"){throw "Invalid Authenticode signature"}',
    '$sha=[System.Security.Cryptography.SHA256]::Create()',
    '[BitConverter]::ToString($sha.ComputeHash($s.SignerCertificate.RawData)).Replace("-","").ToLowerInvariant()'
  ].join('\n'),{VIEWER_DLL:target})
  if (signer!==pin.certificateSha256) throw Error('Unexpected preview signer')
  return ctx.version
}

async function prepare(ctx, input, staging, fresh) {
  const target = path.join(fresh,ctx.name)
  fs.mkdirSync(fresh)
  if (input) {
    const from = path.resolve(input)
    const checksum = fingerprint(from).digest('hex')
    if (mac) run('/usr/bin/ditto',[from,target])
    else fs.copyFileSync(from,target)
    if (fingerprint(target).digest('hex') !== checksum) throw Error('Copy verification failed')
  } else {
    // Only the pinned Mac archive is extracted. Windows ships one signed DLL.
    const file = await download(ctx,staging)
    if (mac) run('/usr/bin/ditto',['-x','-k',file,fresh])
    else fs.renameSync(file,target)
    if (fs.readdirSync(fresh).length!==1 || !fs.existsSync(target)) throw Error('Unexpected preview archive contents')
  }
  const digest = fingerprint(target).digest('hex')
  const version = validateViewer(target,ctx,input ? null : ctx.pin)
  const record = {digest,version,assetSha256:input ? null : ctx.pin.sha256}
  fs.writeFileSync(path.join(fresh,'installed.json'),JSON.stringify(record)+'\n',{flag:'wx'})
}

export async function files(id, args, version, manifest) {
  const [action,input] = args
  const help = id+' files status [--json] | install [PATH] | update [PATH] | uninstall\n'+
    'Install the signed preview for this CLI version. A local PATH uses your own trusted .app or native Windows DLL (x64 or ARM64) instead.'
  if (!action || action==='--help' || action==='-h') return console.log(help)
  const adding = action==='install' || action==='update'
  if (action==='status' && (args.length===1 || args.length===2 && input==='--json')) {
    const info = fileStatus(id,version,manifest)
    console.log(input ? JSON.stringify(info) : info.message)
    if (info.supported && info.installed===null) process.exitCode=1
    return
  }
  if (adding ? args.length>2 || (args.length===2 && (!input || input.startsWith('-') ||
      !input.toLowerCase().endsWith(mac ? '.app' : '.dll'))) : action!=='uninstall' || args.length!==1) throw Error(help)
  const ctx = context(id,version,manifest)
  const {home,folder} = ctx
  const before = installed(ctx)
  if (before && action==='install') {
    if (input) throw Error('Already installed. Use '+id+' files update PATH')
    return console.log(status(ctx,before).message)
  }
  if (!before && action==='update') throw Error('Run '+id+' files install first.')
  if (!before && !adding) return console.log('Desktop previews are not installed.')
  if (adding && !input && !ctx.available) throw Error(unavailable(ctx))
  fs.mkdirSync(home,{recursive:true})
  const staging = fs.mkdtempSync(path.join(home,'.'+id+'-preview-'))
  const old = path.join(staging,'old')
  const fresh = path.join(staging,'new')
  let moved = false
  try {
    if (adding) await prepare(ctx,input,staging,fresh)
    if (JSON.stringify(installed(ctx))!==JSON.stringify(before))
      throw Error('Installation changed during setup. Try again.')
    // Keep Windows registrations in place across a swap at the same path.
    // If Explorer locks the DLL, leave its current copy and registration alone.
    if (before) {
      try {
        if (mac) registration(ctx,'remove')
        // Windows can move the folder even while Explorer has the DLL mapped.
        // Probe write access without truncating it, before swapping any files.
        else fs.closeSync(fs.openSync(ctx.app,'r+'))
        fs.renameSync(folder,old)
      } catch (error) {
        if (mac) registration(ctx,'add')
        if (!mac) throw Error('Close Explorer previews and try again. '+error.message)
        throw error
      }
    }
    try {
      if (adding) {
        fs.renameSync(fresh,folder)
        moved = true
        registration(ctx,!mac && before ? 'repair' : 'add')
        if (mac) {
          // Discovery lags behind PlugInKit during rapid reinstalls. Retry only
          // absent providers, preserving disabled ones and other copies.
          const settle = () => new Promise(resolve => setTimeout(resolve, 1000))
          await settle()
          if (fileStatus(id,version,manifest).registered === false) {
            macRegistration(ctx,'repair')
            await settle()
          }
        }
      } else if (!mac) registration(ctx,'remove')
    } catch (error) {
      if (moved) {
        if (mac) { try { registration(ctx,'remove') } catch {} }
        fs.renameSync(folder,fresh)
      }
      if (before) {
        fs.renameSync(old,folder)
        if (mac) registration(ctx,'add')
      }
      throw error
    }
    if (before) fs.rmSync(old,{recursive:true})
    if (adding) {
      const info = fileStatus(id,version,manifest)
      console.log('Installed. '+info.message)
      if (info.registered && !info.disabled) console.log(guidance)
    } else console.log('Preview companion removed.')
  } finally {
    if (!fs.existsSync(old)) fs.rmSync(staging,{recursive:true,force:true})
    else console.warn('Previous installation preserved at '+old)
  }
}
