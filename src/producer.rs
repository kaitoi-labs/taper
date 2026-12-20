//! Identity shared by the delivery writers. Archived files keep their original
//! producer even when verified by a different release or package name.
pub(crate) struct Producer {
    pub name: String,
    pub version: String,
    pub legacy: bool,
}

impl Default for Producer {
    fn default() -> Self {
        Self {
            name: env!("CARGO_PKG_NAME").into(),
            version: env!("CARGO_PKG_VERSION").into(),
            legacy: false,
        }
    }
}

impl Producer {
    pub fn legacy() -> Self {
        Self {
            legacy: true,
            ..Self::default()
        }
    }

    // Never interpolate arbitrary text from a saved manifest into a header.
    pub fn from_fields(name: &str, version: &str) -> Option<Self> {
        let valid = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_+.-".contains(&c))
        };
        (valid(name) && valid(version)).then(|| Self {
            name: name.into(),
            version: version.into(),
            legacy: false,
        })
    }

    pub fn title(&self) -> String {
        let mut title = self.name.clone();
        if let Some(first) = title.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        title
    }

    pub fn label(&self) -> String {
        format!("{} {}", self.title(), self.version)
    }

    pub fn url(&self) -> String {
        format!("https://kaitoi.io/{}", self.name)
    }

    pub fn credit(&self) -> String {
        format!("Generated with {} ({})", self.label(), self.url())
    }
}
