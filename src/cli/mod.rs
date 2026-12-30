mod examples;
#[cfg(all(feature = "mechanism", not(target_arch = "wasm32")))]
mod mechanism;
#[cfg(all(feature = "photo", not(target_arch = "wasm32")))]
mod photo;
#[cfg(all(feature = "mechanism", not(target_arch = "wasm32")))]
mod simulate;
use modeling::report::{check, inspect, inspect_draft};
use modeling::{
    language::{self, Overrides},
    mesh::{Layout, Resolution},
    output::{self, MeshFile, StepLayout},
    revision::{self, Changes, Document},
    store::{self, Action, Snapshot},
    Result,
};
use std::{collections::BTreeSet, env, fs, path::Path, process::ExitCode};

const NAME: &str = env!("CARGO_PKG_NAME");
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn run() -> Result<()> {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    match cmd.as_str() {
        "-V" | "--version" => {
            println!("{NAME} {VERSION}");
            return Ok(());
        }
        "" | "-h" | "--help" => {
            let photo = if cfg!(all(feature = "photo", not(target_arch = "wasm32"))) {
                format!("\n  {NAME} photo IMAGE [--plan PLAN.json] [--next IMAGE | --compare SAVED CANDIDATE] [--output NEW.png]")
            } else {
                String::new()
            };
            #[cfg(all(feature = "mechanism", not(target_arch = "wasm32")))]
            let photo = format!("{photo}\n  {NAME} {}\n  {NAME} simulate INPUT [--mechanism FILE] [--chord-um N] [--install] [--no-open]\n  {NAME} simulate example [NAME] [--chord-um N] [--install] [--no-open]", mechanism::USAGE);
            println!("{NAME} {VERSION}{photo}\n  {NAME} doctor [--json]  Check optional agent tools with Node.js 20.11+\n  {NAME} tools install [--replay | --vision]\n  {NAME} files status [--json] | install [PATH] | update [PATH] | uninstall\n  {NAME} replay REPORT|SCRIPT --output NEW.mp4 [--help]\n  {NAME} example [SLUG [DIRECTORY]]   List examples, print one, or create SLUG.{NAME} without overwriting\n  {NAME} spec [brief|checks]\n  {NAME} seats INPUT [--set field=value ...]  Print candidate clearance checks for aligned circular seats\n  {NAME} check INPUT [--checks RULES] [--set field=value ...] [--against BASE] [--expect kind=path ...]\n    Compare all part changes and group frames. Without --against, --set compares to the original input. Declare each intended change with --expect or check expects no changes.\n    Kinds are added, removed, reshaped, moved, recolored, reparented and group.\n    For export and deliver, use --against BASE with optional --expect kind=path entries to check the full design before writing.\n  --draft on export (GLB, OBJ, STL), preview, views or inspect uses the largest rounding that fits, or opens a bend, where the authored one cannot be built, and lists each change. STEP and deliver need the authored sizes.\n  {NAME} params INPUT  List named dimensions and angles without building solids.\n  {NAME} inspect INPUT [--set field=value ...]\n  {NAME} export INPUT OUTPUT.step|.glb|.stl|.obj [--atlas SIZE] [--step-layout auto|separate|grouped] [--flush sync|buffered] [--checks RULES] [--part PATH] [--set field=value ...] [--segments N | --chord 0.02mm [--min-radial N]] [--layout shared|rings|compact|assembly|lightweight|loops|seams (last two OBJ only)]\n    --atlas packs UVs for OBJ or GLB, including the GLB from deliver. SIZE is a power of two from 256 to 16384.\n    --layout rings retains more circles on drilled walls. Lightweight uses assembly sampling with fewer wire faces where possible. Check patterned finishes before delivery. Compact simplifies wall and planar divisions. With --chord it also balances wire sections, whose corners can extend outside the nominal circle. Shared is the default. Loops adds support rings on long closed quad strips in OBJ. Seams adds strips along sharp edges. For edits, select adjacent support vertices too.\n    --chord auto selects a display target and defaults to assembly layout. Explicit --chord sets STL, GLB and OBJ resolution from stock radius or half the shell width. Arc handles also account for bend and tube size. Sweeps adapt both the angle and the height spacing. OBJ exports mixed quads and triangles in millimetres. It is not a total error bound.\n  {NAME} deliver INPUT NEW_FOLDER [--atlas SIZE] [--step-layout auto|separate|grouped] [--flush sync|buffered] [--checks RULES] [--part PATH] [--set field=value ...] [--segments N | --chord 0.02mm [--min-radial N]] [--layout shared|rings|compact|assembly|lightweight]\n  {NAME} save INPUT OUTPUT.{NAME} [--set field=value ...]\n  {NAME} views INPUT NEW_FOLDER [iso front top ...] [--set field=value ...]  PNGs only. Also back, left, right.\n  {NAME} preview INPUT OUT.ppm [--part PATH] [--chord LENGTH | --segments N] [--layout compact|assembly|lightweight|shared|rings]\n    --part uses one exact part name from inspect. Placement and assembly fits are preserved.\n  {NAME} init INPUT FOLDER\n  {NAME} edit FOLDER --base N --set field=value\n  {NAME} undo FOLDER --base N\n  {NAME} upgrade FOLDER --base N\n  {NAME} verify FOLDER\n  {NAME} audit FOLDER\n    Verify requires exact replay. Audit reports archive integrity and replay separately. Upgrade saves a new revision with the current generator.");
            return Ok(());
        }
        #[cfg(all(feature = "mechanism", not(target_arch = "wasm32")))]
        "simulate" => return simulate::run(args),
        "doctor" | "tools" | "replay" | "files" => {
            // Share the optional host tooling with npm. The modeler stays standalone.
            const PROGRAM: &str = concat!(
                include_str!("files.mjs"),
                "\n",
                include_str!("tools.mjs"),
                r#"
const [id, version, pins, exe, skills, ...args] = process.argv.slice(2)
try {
  const manifest = JSON.parse(pins)
  if (args[0]==='files') await files(id,args.slice(1),version,manifest)
  else await tools(id,args,[exe],skills,args[0]==='doctor' ? fileStatus(id,version,manifest) : null)
} catch (e) { console.error(e.message); process.exitCode = 1 }
"#
            );
            // Keep the host modules off the Windows command line.
            use std::{io::Write, process::Stdio};
            let mut child = std::process::Command::new("node")
                .args(["--input-type=module", "-", NAME, VERSION])
                .arg(include_str!("previews.json"))
                .arg(env::current_exe().map_err(|e| e.to_string())?)
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(".agents/skills"))
                .arg(cmd)
                .args(args)
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Optional agent tools need Node.js 20.11+ ({e}). Modeling and exports still work."))?;
            let written = child.stdin.take().unwrap().write_all(PROGRAM.as_bytes());
            let status = child.wait().map_err(|e| e.to_string())?;
            written.map_err(|e| e.to_string())?;
            return if status.success() {
                Ok(())
            } else {
                Err("Optional tool command failed".into())
            };
        }
        "params" => {
            let input = args.next().ok_or("missing input source")?;
            if args.next().is_some() {
                return Err("expected only an input script".into());
            }
            let source = fs::read_to_string(&input).map_err(|e| format!("{input}: {e}"))?;
            println!("{}", modeling::report::params(&source)?);
            return Ok(());
        }
        "example" => return examples::run(args),
        "spec" => {
            let reference = match (args.next().as_deref(), args.next()) {
                (None, None) => language::spec(),
                (Some("brief"), None) => language::brief(),
                (Some("checks"), None) => language::check_guide(),
                _ => return Err("use spec, spec brief or spec checks".into()),
            };
            print!("{reference}");
            return Ok(());
        }
        "views" | "seats" | "check" | "inspect" | "export" | "deliver" | "save" | "preview"
        | "init" | "edit" | "undo" | "verify" | "audit" | "upgrade" => {}
        _ => return Err("unknown command. Use --help.".into()),
    }
    let input = args.next().ok_or("missing input source")?;
    let target = if matches!(
        cmd.as_str(),
        "seats" | "check" | "inspect" | "edit" | "undo" | "verify" | "audit" | "upgrade"
    ) {
        None
    } else {
        Some(args.next().ok_or("missing output path")?)
    };
    let mut expected = BTreeSet::new();
    let mut against = None;
    let mut checks = None;
    let mut settings = Overrides::new();
    let mut segments = None;
    let mut base = None;
    let mut chord = None;
    let mut automatic = false;
    let mut minimum = None;
    let mut flush = None;
    let mut layout = None;
    let mut atlas = None;
    let mut step_layout = None;
    let mut part = None;
    let compares = matches!(cmd.as_str(), "check" | "export" | "deliver");
    let mut cameras = 0;
    let mut draft = false;
    while let Some(k) = args.next() {
        if k == "--draft" && !draft {
            if !matches!(cmd.as_str(), "export" | "preview" | "views" | "inspect") {
                return Err(format!("--draft is for looking at unfinished work with export, preview, views or inspect. {cmd} needs the authored sizes"));
            }
            draft = true;
            continue;
        }
        if cmd == "views" && k != "--set" {
            let i = output::VIEWS
                .iter()
                .position(|file| file.strip_suffix(".png") == Some(&k))
                .ok_or("expected iso, front, back, left, right, top or --set")?;
            if cameras & (1 << i) != 0 {
                return Err("duplicate view".into());
            }
            cameras |= 1 << i;
            continue;
        }
        let v = args.next().ok_or("missing option value")?;
        match k.as_str() {
            "--atlas" if matches!(cmd.as_str(),"export"|"deliver") && atlas.is_none() => {
                atlas=Some(v.parse::<usize>().map_err(|_|"invalid atlas size")?);
            }
            "--step-layout" if matches!(cmd.as_str(),"export"|"deliver") && step_layout.is_none() => {
                step_layout=Some(match v.as_str(){
                  "auto"=>StepLayout::Auto, "separate"=>StepLayout::Separate, "grouped"=>StepLayout::Grouped, _=> return Err("choose auto, separate or grouped for --step-layout".into())
                });
            }
            "--flush" if matches!(cmd.as_str(), "deliver" | "export") && flush.is_none() => {
                flush = Some(match v.as_str() {
                    "sync" => store::Flush::Sync,
                    "buffered" => store::Flush::Buffered,
                    _ => return Err("choose sync or buffered".into()),
                })
            }
            "--checks" if compares && checks.is_none() => checks = Some(v),
            "--against" if compares && against.is_none() => against = Some(v),
            "--expect" if compares => {
                if !v
                    .split_once('=')
                    .is_some_and(|(kind, path)| !kind.is_empty() && !path.is_empty())
                    || !expected.insert(v)
                {
                    return Err("expected a unique kind=path".into());
                }
            }
            "--part"
                if part.is_none() && matches!(cmd.as_str(), "deliver" | "export" | "preview") =>
            {
                part = Some(v)
            }
            "--base" if base.is_none() && matches!(cmd.as_str(), "edit" | "undo" | "upgrade") => {
                base = Some(v.parse::<u64>().map_err(|_| "invalid revision")?)
            }
            "--set"
                if !matches!(
                    cmd.as_str(),
                    "init" | "undo" | "verify" | "audit" | "upgrade"
                ) =>
            {
                let (field, value) = v.split_once('=').ok_or("expected name=value")?;
                if value.contains(['\n', '\r'])
                    || value.contains("//")
                    || settings.insert(field.into(), value.into()).is_some()
                {
                    return Err(format!("invalid or duplicate override {field}"));
                }
            }
            "--layout"
                if layout.is_none() && matches!(cmd.as_str(), "deliver" | "export" | "preview") =>
            {
                layout =
                    Some(match v.as_str() {
                        "rings" => Layout::Rings,
                        "shared" => Layout::Shared,
                        "compact" => Layout::Compact,
                        "assembly" => Layout::Assembly,
                        "lightweight" => Layout::Lightweight,
                        "loops" => Layout::Loops,
                        "seams" => Layout::Seams,
                        _ => return Err(
                            "expected shared, rings, compact, assembly, lightweight, loops or seams (last two OBJ only)"
                                .into(),
                        ),
                    })
            }
            "--min-radial"
                if minimum.is_none()
                    && matches!(cmd.as_str(), "export" | "deliver" | "preview") =>
            {
                minimum = Some(v.parse::<usize>().map_err(|_| "bad radial count")?)
            }
            "--chord"
                if matches!(cmd.as_str(), "export" | "deliver" | "preview")
                    && chord.is_none() && !automatic
                    && segments.is_none() =>
            {
                automatic=v=="auto";
                if !automatic {chord=Some(language::length_literal(&v)?)}
            }
            "--segments"
                if chord.is_none() && !automatic
                    && segments.is_none()
                    && !matches!(cmd.as_str(), "undo" | "verify" | "audit" | "upgrade") =>
            {
                segments = Some(v.parse::<usize>().map_err(|_| "bad segment count")?)
            }
            _ => return Err(format!("invalid option {k}")),
        }
    }
    if matches!(
        cmd.as_str(),
        "init" | "edit" | "undo" | "verify" | "audit" | "upgrade"
    ) {
        let root = Path::new(target.as_ref().unwrap_or(&input));
        let snapshot = match cmd.as_str() {
            "init" => store::commit(
                root,
                None,
                Action::Init(fs::read_to_string(&input).map_err(|e| e.to_string())?),
                segments,
            )?,
            "verify" | "audit" => {
                let mut report = Snapshot::audit(root, cmd == "verify")?;
                if cmd == "verify" {
                    // Preserve the original machine-readable snapshot contract.
                    if let Some(warning) = report["verification"]["warning"].as_str() {
                        eprintln!("{warning}");
                    }
                    report.as_object_mut().unwrap().remove("verification");
                }
                println!("{report}");
                return Ok(());
            }
            "upgrade" => store::commit(root, base, Action::Upgrade, None)?,
            "edit" => store::commit(root, base, Action::Edit(settings), segments)?,
            _ => store::commit(root, base, Action::Undo, None)?,
        };
        println!(
            "{}",
            serde_json::json!({"head":snapshot.head,"manifest":snapshot.manifest})
        );
        return Ok(());
    }
    let source = if Path::new(&input).is_dir() {
        if cmd != "inspect" {
            return Err(
                "use the immutable files referenced by HEAD, or inspect the document".into(),
            );
        }
        Snapshot::current(Path::new(&input), false)?.source
    } else {
        fs::read_to_string(&input).map_err(|e| format!("{input}: {e}"))?
    };
    if cmd == "views" {
        let folder = target.ok_or("missing output folder")?;
        if cameras == 0 {
            cameras = 1 | 2 | 32;
        }
        let images = if draft {
            let (images, notes) = output::draft_views(&source, cameras, &settings)?;
            report_draft(&notes);
            images
        } else {
            output::views_with(&source, cameras, &settings)?
        };
        fs::create_dir(&folder).map_err(|e| e.to_string())?;
        for (name, bytes) in images {
            let path = Path::new(&folder).join(name);
            fs::File::create_new(&path)
                .and_then(|mut f| std::io::Write::write_all(&mut f, &bytes))
                .map_err(|e| e.to_string())?;
            println!("{}", path.display());
        }
        return Ok(());
    }
    if draft && cmd == "inspect" && against.is_none() && checks.is_none() {
        let (scene, changes) = revision::draft_edit(&source, &settings)?;
        report_draft(scene.drafted());
        if changes.is_none() {
            eprintln!("The script without --set has no draft to compare, so changes are unknown.");
        }
        println!("{}", inspect_draft(&scene, changes.as_ref()));
        return Ok(());
    }
    let sketch = if draft {
        let scene = revision::draft(&language::edited(&source, &settings)?)?;
        report_draft(scene.drafted());
        Some(scene)
    } else {
        None
    };
    let doc = if draft {
        None
    } else {
        Some(Document::open(&source)?)
    };
    let proposal = match &doc {
        Some(doc) if !settings.is_empty() => Some(doc.propose(settings.clone())?),
        _ => None,
    };
    let scene = match (&sketch, &proposal, &doc) {
        (Some(scene), ..) => scene,
        (_, Some(p), _) => p.scene(),
        (_, _, Some(doc)) => doc.current().scene(),
        _ => unreachable!("a scene is drafted or opened"),
    };
    if let Some(file) = &checks {
        let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        modeling::eval::verify_checks(scene, &language::checks(&text)?)
            .map_err(|e| format!("{file}: {e}"))?;
    }
    if target.is_none() && segments.is_some() {
        return Err("segments only apply to meshes".into());
    }
    if cmd == "seats" {
        print!("{}", language::seat_checks(scene)?);
        return Ok(());
    }
    if cmd != "check" && against.is_none() && !expected.is_empty() {
        return Err("output expectations require --against".into());
    }
    if cmd == "check" || against.is_some() {
        let diff = if let Some(path) = against {
            let base =
                Document::open(&fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?)?;
            Some(Changes::between(base.current().scene(), scene))
        } else {
            None
        };
        let no_expectations = expected.is_empty();
        let report = check(
            scene,
            diff.as_ref()
                .or_else(|| proposal.as_ref().map(|p| &p.changes)),
            expected,
        )?;
        println!("{report}");
        if report["ok"] != true {
            if no_expectations {
                return Err("change scope mismatch: expected no changes. Use --expect kind=path for each intended change, or inspect to review the model.".into());
            }
            return Err("change scope mismatch".into());
        }
        if cmd == "check" {
            return Ok(());
        }
    }
    let Some(target) = target else {
        println!(
            "{}",
            inspect(
                scene,
                proposal
                    .as_ref()
                    .map_or(&Changes::default(), |p| &p.changes),
            )
        );
        return Ok(());
    };
    let path = Path::new(&target);
    if let Ok(dest) = fs::canonicalize(path) {
        for source in std::iter::once(&input).chain(checks.iter()) {
            if fs::canonicalize(source).is_ok_and(|p| p == dest) {
                return Err("choose a different path to preserve the input".into());
            }
        }
    }
    check_destination(path)?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if cmd != "deliver" && step_layout.is_some() && !matches!(ext.as_str(), "step" | "stp") {
        return Err("--step-layout requires a STEP export".into());
    }
    let fixed = segments.unwrap_or(output::DEFAULT_SEGMENTS);
    let visual = cmd == "preview" || (cmd == "export" && ext == "glb");
    if (automatic || chord.is_some())
        && !visual
        && cmd != "deliver"
        && !matches!(ext.as_str(), "stl" | "obj")
    {
        return Err("chord targets require GLB, STL or OBJ".into());
    }
    // Bare visual requests may adapt. Explicit settings and manufacturing
    // deliveries stay reproducible. A fixed-only shape still gets a view.
    let plan = if automatic {
        Some(Resolution::automatic(scene)?)
    } else if let Some(t) = chord {
        Some(Resolution::by_chord(scene, t)?)
    } else if visual && segments.is_none() && minimum.is_none() && layout.is_none() {
        let q = Resolution::automatic(scene).ok();
        q.filter(|p| scene.parts().len() > 1 || p.uniform_count().is_none())
    } else {
        None
    };
    let quality = if let Some(mut plan) = plan {
        if chord.is_none() {
            layout.get_or_insert(Layout::Assembly);
            eprintln!(
                "Automatic display target {} µm",
                Resolution::display_target(scene).nm() / 1000
            );
        }
        if let Some(n) = minimum {
            plan = plan.with_radial_floor(n)?;
        }
        if let Some(n) = plan
            .uniform_count()
            .filter(|_| !matches!(layout, Some(Layout::Assembly | Layout::Lightweight)))
        {
            eprintln!("Circular chord target selects {n} segments");
        } else {
            eprintln!("Chord target selects independent sampling counts");
        }
        plan
    } else {
        if minimum.is_some() {
            return Err("--min-radial requires --chord".into());
        }
        fixed.into()
    };
    let mut selection = match &part {
        Some(name) => output::Target::part(scene, name)?,
        None => scene.into(),
    };
    if let Some(side) = atlas {
        if cmd != "deliver" && !matches!(ext.as_str(), "glb" | "obj") {
            return Err("--atlas requires GLB or OBJ".into());
        }
        selection = selection.with_atlas(side)?;
    }
    if cmd == "deliver" {
        return store::deliver_with_options(
            selection,
            path,
            quality,
            layout.unwrap_or_default(),
            flush.unwrap_or(store::Flush::Sync),
            step_layout.unwrap_or_default(),
        );
    }
    if cmd != "preview" && layout.is_some() && !matches!(ext.as_str(), "glb" | "stl" | "obj") {
        return Err("layout requires a mesh output".into());
    }
    let mesh =
        |selection, kind| output::encode_mesh(selection, kind, quality, layout.unwrap_or_default());
    let data = match (cmd.as_str(), ext.as_str()) {
        ("preview", "ppm") => {
            output::encode_preview(selection, quality, layout.unwrap_or_default())?
        }
        ("save", suffix)
            if segments.is_none() && (suffix == "model" || suffix.eq_ignore_ascii_case(NAME)) =>
        {
            proposal
                .as_ref()
                .map_or(source.as_str(), |p| p.source())
                .as_bytes()
                .to_vec()
        }
        ("save", _) => {
            return Err(format!(
                "save requires a .{NAME} script path without mesh options"
            ))
        }
        ("export", "step" | "stp") if segments.is_none() => {
            if step_layout == Some(StepLayout::Grouped) {
                eprintln!("Grouped STEP for editing. Check each volume against the separate export. Use separate for dimensional checks.");
                output::encode_grouped_step(selection)?
            } else {
                output::encode_step(selection, step_layout.unwrap_or_default())?
            }
        }
        ("export", "glb") => mesh(selection, MeshFile::Glb)?,
        ("export", "obj") => mesh(selection, MeshFile::Obj)?,
        ("export", "stl") => mesh(selection, MeshFile::Stl)?,
        _ => {
            return Err(
                "unsupported extension or options. Only mesh outputs accept --segments.".into(),
            )
        }
    };
    output::publish_with_flush(path, &data, flush.unwrap_or(store::Flush::Sync))?;
    if let Some(name) = part {
        eprintln!("Wrote part {name} to {target}");
    } else {
        eprintln!("Wrote {} parts to {target}", scene.parts().len());
    }
    Ok(())
}
fn report_draft(notes: &[String]) {
    for note in notes {
        eprintln!("{note}");
    }
    if !notes.is_empty() {
        eprintln!("Draft only. Put these sizes or your own in the script before the final export.");
    }
}

pub(super) fn main() -> ExitCode {
    #[cfg(all(feature = "mechanism", not(target_arch = "wasm32")))]
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("mechanism")) {
        return mechanism::main();
    }
    #[cfg(all(feature = "photo", not(target_arch = "wasm32")))]
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("photo")) {
        return photo::main(env::args().skip(2));
    }
    if let Err(e) = run() {
        eprintln!("{NAME}: {e}");
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}

fn check_destination(path: &Path) -> Result<()> {
    // An export must never overwrite an archived file through its path.
    if let Some(dir) = path.parent().and_then(|p| fs::canonicalize(p).ok()) {
        if dir.join("manifest.json").is_file()
            && dir.parent().is_some_and(|d| d.join("HEAD").is_file())
        {
            return Err("choose a path outside the immutable revision".into());
        }
    }
    Ok(())
}
