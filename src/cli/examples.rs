//! Read embedded scripts even when the executable is moved away from the checkout.
use super::{Result, NAME};
use std::{fs::File, io::Write, path::Path};

const EXAMPLES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/examples.rs"));

pub(super) fn run(mut args: impl Iterator<Item = String>) -> Result<()> {
    let Some(key) = args.next() else {
        for (slug, _) in EXAMPLES {
            println!("{slug}");
        }
        return Ok(());
    };
    let (_, source) = EXAMPLES
        .iter()
        .find(|(slug, _)| *slug == key)
        .ok_or_else(|| format!("unknown example {key}. List choices with {NAME} example"))?;
    if let Some(dir) = args.next() {
        if args.next().is_some() {
            return Err("use example NAME [DIRECTORY]".into());
        }
        let path = Path::new(&dir).join(format!("{key}.{NAME}"));
        super::check_destination(&path)?;
        File::create_new(&path)
            .and_then(|mut f| f.write_all(source.as_bytes()))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{}", path.display());
    } else {
        print!("{source}");
    }
    Ok(())
}
