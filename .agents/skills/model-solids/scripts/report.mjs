// Create an offline build report. Each update publishes its assets first,
// then replaces the manifest so an open report only sees finished files.
import { createHash, randomUUID } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, renameSync, unlinkSync, writeFileSync } from 'node:fs'
import { basename, extname, join } from 'node:path'
import { parseArgs } from 'node:util'
import { deflateSync } from 'node:zlib'

const usage = `node scripts/report.mjs start NEW_FOLDER --title NAME [--photo IMAGE] [--model MODEL] [--prompt TEXT] [--portrait] [--record]
node scripts/report.mjs update FOLDER --preview PPM --script SOURCE [--capture IMAGE --note TEXT] [--glb FILE --step FILE]
node scripts/report.mjs finish FOLDER [--cycles IMAGE] [--obj FILE --wire IMAGE] [--cad IMAGE] [--summary TEXT] [--checks TEXT]

A new --preview starts a revision. Supply its files then or later. Use --elapsed
for recorded seconds, otherwise the clock starts when the report is created.
With --record at start, captures paired with --script retain earlier source\nrevisions under files/ for a local replay. Only include assets and text you intend to share. Open FOLDER/index.html.`

function save(path, data) {
  const temp = path + '.' + randomUUID()
  writeFileSync(temp, data, { flag: 'wx' })
  try { renameSync(temp, path) }
  catch (error) { unlinkSync(temp); throw error }
}

// PNG needs a CRC for each chunk. Keep compatibility with Node 20.11.
function chunk(tag, data) {
  const out = Buffer.alloc(12 + data.length)
  out.writeUInt32BE(data.length)
  out.write(tag, 4, 'ascii')
  data.copy(out, 8)
  let crc = -1
  for (const byte of out.subarray(4, -4)) {
    crc ^= byte
    for (let i = 0; i < 8; i++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0)
  }
  out.writeUInt32BE(~crc >>> 0, out.length - 4)
  return out
}

const signature = Buffer.from('89504e470d0a1a0a', 'hex')
const end = chunk('IEND', Buffer.alloc(0))

function previewPNG(bytes, report) {
  const header = /^P6\s+(?:# ([^\n]+)\n)?(\d+)\s+(\d+)\s+255\r?\n/.exec(bytes.toString('latin1', 0, 1024))
  if (!header) throw Error('Expected an 8-bit binary P6 preview')
  const [prefix, credit, width, height] = header
  const stride = 3 * width, rgb = bytes.subarray(prefix.length)
  if (!stride || !+height || rgb.length !== stride * height) throw Error('Incomplete preview')
  const info = Buffer.alloc(13)
  info.writeUInt32BE(+width); info.writeUInt32BE(+height, 4)
  info[8] = 8; info[9] = 2
  const rows = Buffer.alloc(rgb.length + Number(height))
  for (let y = 0; y < height; y++) rgb.copy(rows, y * (stride + 1) + 1, stride * y, stride * (y + 1))
  const parts = [signature, chunk('IHDR', info)]
  if (credit) {
    const name = /^Generated with ([\w.-]+)/.exec(credit)
    if (name) report.brand = name[1]
    parts.push(chunk('tEXt', Buffer.from('Software\0' + credit, 'latin1')))
  }
  return Buffer.concat([...parts, chunk('IDAT', deflateSync(rows)), end])
}

function image(dir, file, report) {
  let data = readFileSync(file)
  if (data.toString('ascii', 0, 2) === 'P6') data = previewPNG(data, report)
  let suffix
  if (data.subarray(0, 8).equals(signature) && data.subarray(-12).equals(end)) suffix = '.png'
  else if (data.length >= 4 && data.readUInt16BE() === 0xffd8 && data.readUInt16BE(data.length - 2) === 0xffd9) suffix = '.jpg'
  else if (data.toString('ascii', 0, 4) === 'RIFF' && data.toString('ascii', 8, 12) === 'WEBP'
    && data.length === 8 + data.readUInt32LE(4)) suffix = '.webp'
  else throw Error('Expected a finished PNG, JPEG, WebP or P6 image at ' + basename(file))
  const name = 'images/' + createHash('sha256').update(data).digest('hex').slice(0, 20) + suffix
  if (!existsSync(join(dir, name))) save(join(dir, name), data)
  return name
}

function main() {
  const text = ['title','model','prompt','summary','checks','wire-label','cad-label']
  const files = ['script','glb','step','obj','stl']
  const views = ['photo','preview','wire','cad','cycles']
  const fields = [...text, ...files, ...views, 'capture', 'note', 'elapsed']
  const options = Object.fromEntries(fields.map(key => [key, { type:'string' }]))
  options.record = options.portrait = options.help = { type:'boolean' }
  const { values, positionals } = parseArgs({ options, allowPositionals:true })
  if (values.help) return console.log(usage)
  const [action, dir] = positionals
  if (!['start','update','finish'].includes(action) || positionals.length !== 2) throw Error(usage)
  const state = join(dir, 'build.js'), start = action === 'start'
  const now = Date.now() / 1000
  let report
  if (start) {
    if (existsSync(dir)) throw Error('Choose a new directory for each report')
    report = { started:now, elapsed:0, revision:0, shots:[], files:{}, title:'Model' }
  } else {
    const saved = readFileSync(state, 'utf8')
    if (!saved.startsWith('showBuild(') || !saved.endsWith(');\n')) throw Error('Expected a build report')
    report = JSON.parse(saved.slice('showBuild('.length, -3))
    if (report.done) throw Error('This report is complete. Start a new directory for another build.')
  }
  if (values.record && !start) throw Error('Enable --record at report start')
  if (values.record) report.record = true
  const elapsed = values.elapsed == null ? Math.max(report.elapsed, Math.floor(now - report.started)) : Number(values.elapsed)
  if (!Number.isSafeInteger(elapsed) || elapsed < report.elapsed) throw Error('Invalid time or checkpoint precedes the last update')
  if (values.capture && !values.note) throw Error('Give each capture a short --note')
  if (start) {
    mkdirSync(dir, { recursive:true })
    mkdirSync(join(dir,'images')); mkdirSync(join(dir,'files'))
  }
  report.elapsed = elapsed
  report.revision++
  report.done = action === 'finish'
  if (values.portrait) report.portrait = true
  if (values.preview) {
    report.files = {}
    for (const key of ['cycles','cad','wire','source','wire_label','cad_label','checks']) delete report[key]
  }
  for (const key of text) if (values[key]) report[key.replace('-', '_')] = values[key]
  for (const key of views) {
    if (!values[key]) continue
    try { report[key] = image(dir, values[key], report) }
    catch (error) {
      if (key !== 'cycles' || !report.preview) throw error
      console.warn('Keeping native preview. ' + error.message)
    }
  }
  if (values.capture) report.shots.push({ src:image(dir, values.capture, report), time:elapsed, note:values.note })
  for (const kind of files) {
    const path = values[kind]
    if (!path) continue
    const data = readFileSync(path)
    if (!data.length) throw Error('Empty ' + kind + ' file')
    if (kind === 'script') {
      report.source = data.toString('utf8')
      if (report.record && values.capture) {
        const snapshot = 'files/revisions/' + report.revision + '.txt'
        mkdirSync(join(dir, 'files/revisions'), {recursive:true})
        save(join(dir, snapshot), data)
        report.shots.at(-1).script = snapshot
      }
      const ext = extname(path).slice(1)
      if (ext) report.brand = ext[0].toUpperCase() + ext.slice(1)
    }
    const name = 'files/' + basename(path).replace(/[^a-zA-Z0-9_.-]/g, '_')
    save(join(dir, name), data)
    report.files[kind] = name
  }
  if (report.done && !report.preview) throw Error('Supply the final --preview before finishing')
  save(state, 'showBuild(' + JSON.stringify(report) + ');\n')
  const index = join(dir,'index.html')
  if (start) save(index, page)
  console.log(index)
}

const page = String.raw`<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Build report</title>
<style>
:root{--ink:#17160f;--paper:#f8f7f3;--dim:#646252;--line:#dcd8ce;--orange:#ff5c1a;--mono:'SF Mono',Menlo,Consolas,'Liberation Mono',monospace}
*{box-sizing:border-box}body{margin:0;background:#eceae3;color:var(--ink);font:16px/1.45 'Helvetica Neue',Helvetica,Arial,sans-serif}
main{max-width:1300px;margin:clamp(0px,2vw,36px) auto;padding:0 clamp(18px,4vw,60px);background:var(--paper);border:1px solid var(--line);box-shadow:0 12px 40px #2c260e0b;border-radius:18px}
header,.row,.tools,nav,footer{display:flex;align-items:center;gap:12px;flex-wrap:wrap}header,.row,footer{justify-content:space-between}
header,footer{padding:20px 0}section{border-top:1px solid var(--line);padding:32px 0}
h1,h2,p,figure{margin:0}h1,h2{letter-spacing:-.052em;line-height:1.04}h1{font-size:clamp(40px,5.2vw,76px)}h2{font-size:clamp(26px,3vw,38px)}
p{color:var(--dim);text-wrap:pretty}main{overflow-wrap:anywhere}#prompt:not(:empty){margin-top:10px;font-size:clamp(16px,1.5vw,20px);letter-spacing:-.018em}
small,figcaption,.tag,time{font:600 12px/1.45 var(--mono);text-transform:uppercase;letter-spacing:.065em;color:var(--dim)}
#logo{display:flex;align-items:center;gap:10px;color:var(--ink)}#status:before{content:'';display:inline-block;width:9px;height:9px;background:var(--orange);border-radius:50%;margin-right:8px}
.done #status:before{background:#23815a}#clock{padding-left:12px;border-left:1px solid var(--line)}
button,a{cursor:pointer;color:inherit;font:inherit;font-weight:600;text-decoration-thickness:1px;text-underline-offset:4px}
button{background:transparent;border:0;padding:0}a:hover,button:hover{color:#ab3906}
:focus-visible{outline:3px solid #dc4a08;outline-offset:4px}#jump{font:700 13px var(--mono);letter-spacing:.04em;text-transform:uppercase;text-decoration:none;background:var(--orange);padding:12px 18px;border:2px solid var(--ink);border-radius:30px;box-shadow:1px 3px var(--ink);color:#fff}
#jump:hover{transform:translateY(-1px)}#jump:active{transform:translateY(2px);box-shadow:none}
#views{display:grid;grid-template-columns:repeat(var(--count,2),minmax(0,1fr));gap:14px;margin-top:26px}
figure{min-width:0}figcaption{margin-bottom:8px}figure p{font-size:13px;margin-top:8px}
.frame{position:relative;width:100%;display:grid;place-items:center;overflow:hidden;border-radius:9px;background:#e9edee;aspect-ratio:1/1}
.frame img{position:absolute;height:100%;width:100%;object-fit:contain}.frame:not(:disabled){cursor:zoom-in}
.frame:after{content:'↗';position:absolute;right:8px;bottom:8px;background:var(--paper);border-radius:50%;width:27px;line-height:27px;color:var(--ink);opacity:0}
.frame:hover:after,.frame:focus-visible:after{opacity:1}.frame:disabled{cursor:default}.frame:disabled:after{display:none}
.portrait #views .frame{aspect-ratio:.76}.portrait #views img{object-fit:cover}.portrait #views .photo img{object-fit:contain}.photo{background:white}
#views.few{max-width:900px;margin-inline:auto}.portrait #views.few{max-width:660px}
#downloads{gap:18px;margin-top:17px;font-size:15px}#downloads:empty{display:none}#summary{font-size:15px;margin-top:15px;max-width:95ch}#summary:empty,#trail:empty{display:none}
#trail{display:grid;grid-auto-flow:column;grid-auto-columns:calc((100% - 64px)/5);overflow-x:auto;scroll-snap-type:x mandatory;gap:16px;padding:4px 0 14px;margin-top:18px;scrollbar-width:thin;scrollbar-color:#bdb9ae transparent}
#trail figure{scroll-snap-align:start}#trail .frame{aspect-ratio:1.15}#trail time{display:block;margin-top:10px;color:var(--ink)}
#trail p{font-size:15px;line-height:1.35;margin-top:4px}#trail .frame:focus-visible{outline-offset:-3px}
.tools button{font-size:14px;line-height:30px;border-radius:7px;border:1px solid #c9c7bc;padding:1px 11px}
.tools button:hover{border-color:currentColor}button:disabled{color:var(--dim);cursor:default}
pre{background:#1c1d1f;color:#f5f4ee;overflow:auto;max-height:360px;border-radius:10px;margin:20px 0 0;padding:22px;font:14px/1.62 var(--mono);tab-size:2}
pre.big{max-height:80vh}code{font:inherit}.kw{color:#ff9768}.str{color:#ffce80}.num{color:#92c9ff}.com{color:#b0b4ae}.op{color:#99e1c3}
footer{border-top:1px solid var(--line)}dialog{padding:12px 16px 16px;border:0;border-radius:12px;color:inherit;background:var(--paper);max-width:96vw}
dialog::backdrop{background:#101110ce}dialog img{display:block;max-width:100%;max-height:78vh;object-fit:contain;margin:12px auto 0}
dialog button{min-width:34px;font-size:20px}dialog p{max-width:70ch;flex:1;min-width:110px;overflow-wrap:anywhere}body:has(dialog[open]){overflow:hidden}
@media(max-width:550px){dialog .row{display:block}dialog .tools{margin-top:8px;gap:6px}dialog .tools button{padding-inline:8px}#pair img{max-height:63vh}}
#pair{display:flex;gap:10px}#pair img{min-width:0}#pair.compare img{width:44vw;height:74vh;object-fit:contain}
#pair img[hidden]{display:none}.tools button:disabled{opacity:.5}
@media(max-width:900px){main{border:0;border-radius:0;margin:0}#views{grid-template-columns:repeat(2,minmax(0,1fr))}#trail{grid-auto-columns:31%}}
@media(max-width:620px){section{padding:24px 0}small,.tag,figcaption,time{font-size:11px}#model{order:3;flex-basis:100%}#views{gap:16px 9px;margin-top:22px}#trail{grid-auto-columns:62%}#downloads{gap:12px}pre{font-size:12px;padding:15px}#jump{font-size:11px;padding:9px 13px}#summary{font-size:14px}}
</style></head><body>
<main>
<header><small id="logo"><svg width="28" height="32" viewBox="155 63 190 217" fill="#ff5618" aria-hidden="true">
<path d="M158 116 250 63 341 115 250 129 213 151 213 176Z M155.5 121 213 193 250 215 272 202 247.5 279.5 155.5 226.5Z M265 138 344.5 120 344.5 226.5 253.5 279.5 287 193 287 151Z"/>
</svg>Build report</small><small id="model"></small><div class="tools" role="status"><small id="status">Opening</small><time id="clock"></time></div></header>
<section><div class="row"><h1 id="title">Model</h1><a id="jump" href="#script" hidden>View script ↓</a></div>
<p id="prompt"></p><div id="views"></div><nav id="downloads" aria-label="Model files"></nav><p id="summary"></p><p id="checks" hidden></p></section>
<section id="history" hidden><div class="row"><h2>Build history</h2><div class="tools"><small id="total"></small>
<button id="back" aria-label="Earlier captures">←</button><button id="next" aria-label="Later captures">→</button></div></div><div id="trail"></div></section>
<section id="script" hidden><div class="row"><h2 id="sourceName">Script</h2><div class="tools"><small id="lines"></small><button id="expand">Expand</button><button id="copy">Copy script</button></div></div>
<pre tabindex="0"><code id="source"></code></pre></section>
<footer><small id="by"></small><a href="#logo">Back to top ↑</a></footer>
</main>
<dialog aria-label="Inspect view"><div class="row"><p id="caption"></p><div class="tools">
<button id="compare" hidden>Compare to photo</button>
<button id="prevImage" aria-label="Previous image" title="Previous image (←)">←</button><button id="nextImage" aria-label="Next image" title="Next image (→)">→</button><button id="close" aria-label="Close">×</button></div></div>
<div id="pair"><img id="original" hidden alt="Reference photo"><img id="zoom" alt=""></div></dialog>
<script>
const $ = id => document.getElementById(id), dialog = document.querySelector('dialog');
const node = (tag, text, cls) => {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  if (cls) el.className = cls;
  return el;
};
const stamp = t => [Math.floor(t / 60), t % 60].map(n => String(n).padStart(2, '0')).join(':');
const set = (id, text) => { $(id).textContent = text || ''; };
let activeImage;
function view(src, label, description, kind) {
  const fig = node('figure'), button = node('button', null, 'frame ' + kind);
  if (label) fig.append(node('figcaption', label));
  if (src) {
    const img = node('img');
    img.alt = [label, description].filter(Boolean).join(' · ');
    img.src = src;
    button.append(img);
    button.onclick = () => {
      activeImage = button;
      $('zoom').src = img.src; $('zoom').alt = img.alt; set('caption', img.alt);
      $('compare').hidden = !current.photo || kind === 'photo';
      compare(dialog.open && !$('original').hidden && !$('compare').hidden);
      if (!dialog.open) dialog.showModal();
    };
  } else {
    button.disabled = true;
    button.append(node('small', 'Awaiting preview'));
  }
  fig.append(button);
  return fig;
}
function compare(on) {
  if (on) $('original').src = current.photo;
  $('original').hidden = !on;
  $('pair').classList.toggle('compare',on);
  set('compare',on ? 'Single view' : 'Compare to photo');
}
function moveImage(step) {
  const buttons = [...document.querySelectorAll('.frame:not(:disabled)')]
    .filter(button => $('original').hidden || !button.classList.contains('photo'));
  const index = buttons.findIndex(button => button === activeImage ||
    (button.parentElement.id && button.parentElement.id === activeImage.parentElement?.id));
  if (buttons.length) buttons[(index + step + buttons.length) % buttons.length].onclick();
}
$('prevImage').onclick = () => moveImage(-1);
$('nextImage').onclick = () => moveImage(1);
dialog.addEventListener('keydown',event => {
  if (event.altKey || event.metaKey || event.ctrlKey) return;
  if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    moveImage(event.key === 'ArrowLeft' ? -1 : 1);
  }
});
$('compare').onclick = () => compare($('original').hidden);
$('close').onclick = () => dialog.close();
dialog.onclick = e => { if (e.target === dialog) dialog.close(); };
for (const dir of [-1,1]) $(dir < 0 ? 'back' : 'next').onclick = () => {
  $('trail').scrollBy({left:dir * ($('trail').firstElementChild.offsetWidth + 16),
    behavior:matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth'});
};
function highlight(text) {
  const token = /(\/\/[^\n]*)|("(?:\\.|[^"\\])*")|(#[\da-fA-F]{6,8}\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[eE][+-]?\d+)?(?:ms|mm|um|nm|cm|deg|rad|in|m|kg\/m3|kg|N\*s\/m|N\*m\*s\/rad|N\/m|N\*m\/rad|N\*m|N)?\b|(?<=\))kg\*m2\b)|(^[ \t]*(?:mechanism|hinge|slide|axis|bearing|site|pose|coverage|base|moving|mass|density|center|inertia|friction|damping|grasp|test_stop|obstacle|sweep|allow_contact|loose|motor|sequence)\b|\b(?:design|language|param|length|angle|count|part|body|color|material|solid|profile|group|let|for|in|if|else|repeat|rotate|translate|pivot|place|finish|surface|path|scale|component|instances|label|row|fit|at|members|layout|assert|override|cast|by|to|boxes|colliders|clearance|between|touch|offset|pads|approach|probe|size)\b(?!\())|(\b[a-zA-Z_]\w*(?=\()|\|>)/gim;
  const frag = document.createDocumentFragment();
  let at = 0;
  for (const match of text.matchAll(token)) {
    frag.append(text.slice(at,match.index), node('span',match[0],['com','str','num','kw','op'][match.slice(1).findIndex(Boolean)]));
    at = match.index + match[0].length;
  }
  frag.append(text.slice(at));
  $('source').replaceChildren(frag);
  set('lines',text.trimEnd().split('\n').length + ' lines');
}
$('expand').onclick = () => set('expand',document.querySelector('pre').classList.toggle('big') ? 'Collapse' : 'Expand');
$('copy').onclick = async () => {
  try {
    await navigator.clipboard.writeText($('source').textContent);
    set('copy','Copied');
  } catch {
    const range = document.createRange();
    range.selectNodeContents($('source')); getSelection().removeAllRanges(); getSelection().addRange(range);
    set('copy','Text selected');
  }
  setTimeout(() => set('copy','Copy script'),2000);
};
let current = {};
function showBuild(d) {
  if (current.revision === d.revision) return;
  const place = ['script','history'].map($).find(el => !el.hidden && el.getBoundingClientRect().top <= 0);
  const top = place?.getBoundingClientRect().top;
  document.body.classList.toggle('done',d.done);
  document.body.classList.toggle('portrait',!!d.portrait);
  document.title = d.title + ' · Build report';
  set('title',d.title); set('model',d.model); set('prompt',d.prompt ? '“' + d.prompt + '”' : '');
  set('status',d.done ? 'Complete' : 'In progress');
  set('clock',stamp(d.elapsed));
  $('checks').hidden = !d.checks;
  set('checks',d.checks && 'Checks · ' + d.checks);
  set('summary',d.summary || (!d.done && d.shots.at(-1)?.note));
  const brand = d.brand ? d.brand + ' ' : '';
  set('by', (brand || 'Model ') + '· Build report');
  const last = d.shots.at(-1);
  const views = [
    ['photo',d.photo,'Reference photo'],
    ['render',d.cycles || d.preview || last?.src,d.cycles ? 'Blender Cycles' : d.preview ? brand + 'preview' : 'Latest capture'],
    ['wire',d.wire,'OBJ wireframe',d.wire_label],
    ['cad',d.cad,'STEP edges',d.cad_label]
  ].filter(v => v[1] || v[0] === 'render');
  const gallery = $('views');
  gallery.style.setProperty('--count',views.length);
  gallery.classList.toggle('few',views.length < 3);
  for (const [kind,src,label,desc] of views) {
    const id = 'slot-' + kind, key = JSON.stringify([src,label,desc]);
    if ($(id)?.dataset.key === key) continue;
    const fig = view(src,label,desc,kind);
    if (kind === 'render' && d.cycles && d.preview) {
      const img = fig.querySelector('img');
      img.onerror = () => {
        img.onerror = null; img.src = d.preview; img.alt = brand + 'preview';
        fig.querySelector('figcaption').textContent = img.alt;
      };
    }
    fig.id = id; fig.dataset.key = key;
    if (desc) fig.append(node('p',desc));
    if ($(id)) $(id).replaceWith(fig); else gallery.append(fig);
  }
  for (const fig of [...gallery.children]) if (!views.some(v => fig.id === 'slot-' + v[0])) fig.remove();
  if (Object.keys(d.files).length) {
    const links = Object.entries(d.files).map(([kind,path]) => {
      const a = node('a',kind === 'script' ? 'Script' : kind.toUpperCase());
      a.href = path; a.download = ''; a.target = '_blank'; a.rel = 'noopener'; return a;
    });
    $('downloads').replaceChildren(node('small','Model files'),...links);
  } else $('downloads').replaceChildren();
  $('history').hidden = !d.shots.length;
  set('total',d.shots.length + (d.shots.length === 1 ? ' capture' : ' captures'));
  const trail = $('trail');
  for (const shot of d.shots.slice(trail.children.length)) {
    const fig = view(shot.src,'',shot.note,'capture');
    fig.append(node('time',stamp(shot.time)),node('p',shot.note)); trail.append(fig);
  }
  $('jump').hidden = $('script').hidden = !d.source;
  if (d.source && current.source !== d.source) {
    set('sourceName',brand + 'script'); highlight(d.source);
  }
  if (place && !place.hidden) window.scrollBy(0,place.getBoundingClientRect().top - top);
  current = d;
}
function refresh() {
  const script = node('script');
  script.onload = script.onerror = () => {
    script.remove();
    if (!current.done) setTimeout(refresh,2500);
  };
  script.src = 'build.js?' + Date.now(); document.head.append(script);
}
refresh();
</script></body></html>`

try { main() }
catch (error) { console.error(error.message); process.exitCode = 1 }
