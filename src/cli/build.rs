//! Generate the native catalog from the same top-level script files shipped with npm.
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=examples");
    let suffix = concat!(".", env!("CARGO_PKG_NAME"));
    let mut files = Vec::new();
    for entry in fs::read_dir("examples")? {
        let entry = entry?;
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        if file.len() > suffix.len() && file.ends_with(suffix) && entry.file_type()?.is_file() {
            files.push(file);
        }
    }
    // Match JavaScript's default filename ordering, including non-ASCII names.
    files.sort_unstable_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));

    let mut out = File::create(Path::new(&env::var_os("OUT_DIR").unwrap()).join("examples.rs"))?;
    writeln!(out, "&[")?;
    for file in files {
        let slug = file.strip_suffix(suffix).unwrap();
        writeln!(
            out,
            r#"({slug:?}, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/", {file:?}))),"#
        )?;
    }
    writeln!(out, "]")
}
