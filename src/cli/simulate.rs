//! Optional local viewer host. Share the command and browser code with npm.
//! The native launcher feeds the host over stdin so it needs no source checkout.
use modeling::Result;
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
};

pub(super) fn run(args: impl Iterator<Item = String>) -> Result<()> {
    let assets = serde_json::json!({
        "index.html":include_str!("simulate/index.html"),
        "style.css":include_str!("simulate/style.css"),
        "app.mjs":include_str!("simulate/app.mjs"),
        "placement.mjs":include_str!("simulate/placement.mjs"),
        "monitor.mjs":include_str!("simulate/monitor.mjs"),
        "physics.mjs":include_str!("simulate/physics.mjs"),
        "controls.mjs":include_str!("simulate/controls.mjs"),
        "scene.mjs":include_str!("simulate/scene.mjs")
    });
    let mut host = Command::new("node")
        .args(["--input-type=module", "-", super::NAME])
        .arg(env::current_exe().map_err(|e| e.to_string())?)
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("The viewer needs Node.js 20.11+ ({e}). MJCF export still works."))?;
    let written = writeln!(
        host.stdin.take().unwrap(),
        "{}\nawait simulate(process.argv[2], process.argv.slice(4), [process.argv[3]], {}).catch(e => {{ console.error(e.message); process.exitCode = 1 }})",
        include_str!("simulate/server.mjs"), assets
    );
    let status = host.wait().map_err(|e| e.to_string())?;
    written.map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Viewer command failed".into())
    }
}
