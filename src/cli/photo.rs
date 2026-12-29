//! Files and command-line syntax stay outside the vision library.
use photo_vision::{run, IMAGE_LIMIT, PLAN_LIMIT};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

type Result<T> = std::result::Result<T, &'static str>;

fn read(path: &str, limit: usize) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|_| "unreadable_file")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > limit as u64 {
        return Err("invalid_input_size");
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "unreadable_file")?;
    if bytes.len() as u64 != meta.len() {
        return Err("input_changed");
    }
    Ok(bytes)
}

fn execute(mut args: impl Iterator<Item = String>) -> Result<()> {
    let Some(first) = args.next() else {
        return Err("usage");
    };
    if matches!(first.as_str(), "-h" | "--help") && args.next().is_none() {
        print!(
            "{}",
            include_str!("../../vision/usage.txt").replace("{cli}", super::NAME)
        );
        return Ok(());
    }
    if first.is_empty() || first.starts_with('-') {
        return Err("usage");
    }
    let mut paths = vec![first];
    let mut plan = None;
    let mut output = None;
    while let Some(option) = args.next() {
        let mut value = || {
            args.next()
                .filter(|v| !v.starts_with('-') && !v.is_empty())
                .ok_or("usage")
        };
        match option.as_str() {
            "--plan" if plan.is_none() => plan = Some(value()?),
            "--next" if paths.len() == 1 => paths.push(value()?),
            "--compare" if paths.len() == 1 => paths.extend([value()?, value()?]),
            "--output" if output.is_none() => output = Some(value()?),
            _ => return Err("usage"),
        }
    }
    let job = match plan {
        Some(path) => read(&path, PLAN_LIMIT)?,
        None if paths.len() == 1 && output.is_none() => br#"{"version":1,"op":"inspect"}"#.to_vec(),
        None if paths.len() == 2 && output.is_none() => br#"{"version":1,"op":"track"}"#.to_vec(),
        None => return Err("plan_required"),
    };
    let frames = paths
        .iter()
        .map(|p| read(p, IMAGE_LIMIT))
        .collect::<Result<Vec<_>>>()?;
    let result = run(&job, &frames)?;
    match (output, result.image.is_empty()) {
        (Some(path), false) => {
            super::check_destination(Path::new(&path)).map_err(|_| "immutable_revision")?;
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|_| "new_file_required")?
                .write_all(&result.image)
                .map_err(|_| "write_failed")?;
        }
        (None, true) => (),
        _ => return Err("output_mismatch"),
    }
    let mut out = std::io::stdout().lock();
    out.write_all(&result.facts)
        .and_then(|_| out.write_all(b"\n"))
        .map_err(|_| "write_failed")
}

pub(super) fn main(args: impl Iterator<Item = String>) -> ExitCode {
    if let Err(code) = execute(args) {
        eprintln!(
            "{}",
            serde_json::json!({"version":1, "error":code, "help":format!("{} photo --help", super::NAME)})
        );
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}
