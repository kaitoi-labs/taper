//! Native adapter. Only this command looks for a companion file.
use modeling::{mechanism, Result};
use std::{
    env, fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(super) const USAGE: &str =
    "mechanism INPUT [--mechanism FILE] [--chord-um N] [--pose NAME | --mjcf] [--output NEW]";

fn emit(path: Option<&Path>, bytes: &[u8]) -> Result<()> {
    if let Some(path) = path {
        super::check_destination(path)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .and_then(|mut f| f.write_all(bytes))
            .map_err(|e| format!("{}: {e}", path.display()))
    } else {
        io::stdout()
            .lock()
            .write_all(bytes)
            .map_err(|e| e.to_string())
    }
}

fn run() -> Result<u8> {
    let mut args = env::args_os().skip(2);
    let design = PathBuf::from(args.next().ok_or(USAGE)?);
    if design.as_os_str() == "--help" {
        println!("{} {USAGE}\nRead one inline mechanism, a sibling .mechanism.json or an explicit description. Defaults to JSON inspection at 5 µm (range 1–100). Exit 2 means review required. Outputs must be new files.", super::NAME);
        return Ok(0);
    }
    let mut file = None;
    let mut output = None;
    let mut pose = None;
    let mut mjcf = false;
    let mut chord = None;
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .filter(|s| !s.is_empty() && !s.to_string_lossy().starts_with("--"))
                .ok_or(USAGE)
        };
        match flag.to_str() {
            Some("--mechanism") if file.is_none() => file = Some(PathBuf::from(value()?)),
            Some("--output") if output.is_none() => output = Some(PathBuf::from(value()?)),
            Some("--pose") if pose.is_none() && !mjcf => {
                pose = Some(value()?.into_string().map_err(|_| USAGE)?)
            }
            Some("--mjcf") if !mjcf && pose.is_none() => mjcf = true,
            Some("--chord-um") if chord.is_none() => {
                chord = Some(value()?.to_str().ok_or(USAGE)?.parse().map_err(|_| USAGE)?)
            }
            _ => return Err(USAGE.into()),
        }
    }
    let chord = chord.unwrap_or(5);
    if !(1..=100).contains(&chord) {
        return Err("chord must be 1..100 micrometres".into());
    }
    let source = fs::read_to_string(&design).map_err(|e| format!("{}: {e}", design.display()))?;
    let optional = file.is_none();
    let file = file.unwrap_or_else(|| design.with_extension("mechanism.json"));
    let description = match fs::read_to_string(&file) {
        Ok(s) => Some(s),
        Err(e)
            if optional
                && e.kind() == ErrorKind::NotFound
                && fs::symlink_metadata(&file).is_err_and(|m| m.kind() == ErrorKind::NotFound) =>
        {
            None
        }
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let request = match pose.as_deref() {
        Some(name) => mechanism::Request::Pose(name),
        None if mjcf => mechanism::Request::Mjcf,
        None => mechanism::Request::Inspect,
    };
    let (data, code) = request.run(&source, description.as_deref(), chord)?;
    emit(output.as_deref(), data.as_bytes())?;
    Ok(code)
}

pub(super) fn main() -> ExitCode {
    match run() {
        Ok(code) => code.into(),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
