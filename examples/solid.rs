//! Exercise the CAD writer directly from the Rust API.
use modeling::{eval::evaluate, language::parse, step};

fn main() -> std::io::Result<()> {
    let source = include_str!(concat!("faceplate.", env!("CARGO_PKG_NAME")));
    let design = parse(source, &Default::default()).expect("valid design");
    let scene = evaluate(&design).expect("feasible plate");
    std::io::Write::write_all(
        &mut std::io::stdout().lock(),
        &step::encode(&scene).unwrap(),
    )
}
