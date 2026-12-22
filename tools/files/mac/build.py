"""Build a standalone macOS app with Quick Look and Finder thumbnails."""
from pathlib import Path
import os, shutil, plistlib, subprocess, sys, tempfile, tomllib
here = Path(__file__).resolve().parent
root = here.parents[2]
pkg = tomllib.loads((root/'Cargo.toml').read_text())['package']
name = pkg['name']
title = name.capitalize()+' Preview'
identifier = 'io.kaitoi.'+name
uti = identifier+'.script'
out = Path(sys.argv[1]).resolve()
app = out/(title+'.app')/'Contents'
identity = os.getenv('SIGN_IDENTITY','-')
architectures = os.getenv('ARCHS', os.uname().machine).split()
targets = {'arm64':'aarch64-apple-darwin','x86_64':'x86_64-apple-darwin'}
target_dir = Path(os.environ.get('CARGO_TARGET_DIR', root/'target')).resolve()

def run(*cmd):
    subprocess.run(cmd,cwd=root,check=True)

def plist(path,props):
    path.write_bytes(plistlib.dumps(props))
    return path

def sign(path, **permissions):
    ent = plist(tmp/'sandbox.plist',{'com.apple.security.'+k:v for k,v in {'app-sandbox':True,**permissions}.items()})
    run('codesign','--force','-s',identity,'--options','runtime','--timestamp=none' if identity=='-' else '--timestamp','--entitlements',ent,path)

def module(dst, exe, info, extension=False):
    (dst/'MacOS').mkdir(parents=True)
    if exe=='Thumbnail':
        (dst/'Resources').mkdir()
        shutil.copy2(icon/'icon_128x128.png',dst/'Resources/Mark.png')
    if exe=='ScriptPreview':
        (dst/'Resources').mkdir()
        shutil.copy2(app/'Resources/Script.icns',dst/'Resources/Script.icns')
    plist(dst/'Info.plist',dict(CFBundleName=exe if extension else title,CFBundleExecutable=exe,
        CFBundleShortVersionString=pkg['version'],CFBundleVersion=pkg['version'],
        CFBundlePackageType='XPC!' if extension else 'APPL',CFBundleInfoDictionaryVersion='6.0',
        LSMinimumSystemVersion='13.0',NSHighResolutionCapable=True,**info))
    binaries=[]
    for arch in architectures:
        binpath=tmp/(exe+'-'+arch)
        switches=['-application-extension','-Xlinker','-e','-Xlinker','_NSExtensionMain'] if extension else [here/'App.swift']
        views=[] if exe=='Thumbnail' else [here/'Orbit.swift',here/'Preview.swift']
        run('swiftc','-parse-as-library','-O','-target',arch+'-apple-macos13.0',here/'Render.swift',
            *views,'-import-objc-header',here.parent/'preview.h',
            target_dir/targets[arch]/'release/examples/libfile_preview.a','-Xlinker','-dead_strip','-Xlinker','-S',*switches,'-o',binpath)
        binaries.append(binpath)
    run('lipo','-create',*binaries,'-output',dst/'MacOS'/exe)
    if extension: sign(dst.parent)
    else: sign(dst.parent,**{'files.user-selected.read-only':True})

if app.parent.exists():
    raise SystemExit('Use a new output folder')
out.mkdir(parents=True,exist_ok=True)
with tempfile.TemporaryDirectory() as t:
    tmp=Path(t)
    for arch in architectures:
        target=targets[arch]
        run('cargo','build','--locked','--release','--example','file_preview','--target',target,'--target-dir',target_dir)
    icon=tmp/'Script.iconset'
    icon.mkdir()
    run('swift',here/'Icon.swift',root/'docs/images/logo-light.svg',icon)
    (app/'Resources').mkdir(parents=True)
    run('iconutil','-c','icns',icon,'-o',app/'Resources/Script.icns')
    for kind,exe in [('thumbnail','Thumbnail'), ('preview','ScriptPreview')]:
        flags=dict(QLThumbnailMinimumDimension=16) if kind=='thumbnail' else dict(QLIsDataBasedPreview=False)
        spec=dict(NSExtensionPointIdentifier='com.apple.quicklook.'+kind,NSExtensionPrincipalClass=exe,
            NSExtensionAttributes=dict(QLSupportedContentTypes=[uti],**flags))
        module(app/'PlugIns'/(exe+'.appex')/'Contents',exe,dict(CFBundleIdentifier=identifier+'.preview.'+kind,
               CFBundleDisplayName=title+' '+kind.capitalize(),NSExtension=spec),True)
    document=dict(CFBundleTypeName=name.capitalize()+' Script',CFBundleTypeRole='Viewer',
        LSHandlerRank='Alternate',LSItemContentTypes=[uti], CFBundleTypeIconFile='Script.icns')
    exported=dict(UTTypeIdentifier=uti,UTTypeDescription=document['CFBundleTypeName'],
        UTTypeConformsTo=['public.plain-text','public.data'],UTTypeIconFile='Script.icns',
        UTTypeTagSpecification={'public.filename-extension':[name]})
    module(app,'Viewer',dict(CFBundleIdentifier=identifier+'.preview',CFBundleIconFile='Script.icns',
        CFBundleDocumentTypes=[document],UTExportedTypeDeclarations=[exported]))
    run('codesign','--verify','--deep','--strict',app.parent)
    print(app.parent)
