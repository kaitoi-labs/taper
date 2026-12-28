//! The two command hosts own file access. Keep validation and output policy here.
use crate::Result;

/// One requested output for the same script and optional companion.
pub enum Request<'a> {
    Inspect,
    Pose(&'a str),
    Mjcf,
}

impl Request<'_> {
    /// Return UTF-8 output and status 0 (success) or 2 (inspection needs review).
    /// Invalid input and refused exports have no output.
    pub fn run(self, source: &str, companion: Option<&str>, chord_um: i64) -> Result<(String, u8)> {
        let Some(checked) = super::inspect_script(source, companion, chord_um)? else {
            return match self {
                Self::Inspect => Ok((
                    "{\"mechanism\":null,\"status\":\"geometry_only\"}\n".into(),
                    0,
                )),
                _ => Err("pose and MJCF require a mechanism".into()),
            };
        };
        let text = match self {
            Self::Inspect => format!("{}\n", checked.report()),
            Self::Pose(name) => checked.pose(name)?,
            Self::Mjcf => checked.mjcf()?,
        };
        Ok((text, if checked.passed() { 0 } else { 2 }))
    }
}
