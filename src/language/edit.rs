use super::*;
use std::borrow::Cow;

pub(crate) struct Statement {
    pub first: usize,
    end: usize,
    pub code: String,
    /// The line and message of a wrong bracket, kept only by [`survey`].
    pub fault: Option<(usize, String)>,
}
impl Statement {
    pub fn opens(&self) -> bool {
        self.code.ends_with('{')
            && !matches!(
                self.code.split_whitespace().next(),
                Some("layout" | "instances")
            )
    }
}

pub(super) const LANGUAGE_POSITION: &str =
    "language may appear only once, immediately after design";

fn check_language(level: &str, line: usize) -> Result<()> {
    if level.is_empty() || level.starts_with('0') || !level.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("line {line}: expected language followed by a positive integer, e.g. language {LANGUAGE_VERSION}"));
    }
    if !matches!(level.parse::<u32>(), Ok(n) if n <= LANGUAGE_VERSION) {
        return Err(format!("line {line}: this script requires language {level}. This reader supports up to language {LANGUAGE_VERSION}. Update the engine or viewer."));
    }
    Ok(())
}

/// Punctuation that would end a field or a statement.
const MARKS: &str = "()[]{}|,#/\"";
const HIDDEN: u32 = 0xe000;

/// A source line without its comment. Punctuation inside a quoted text moves
/// to a private range, so only [`reveal`] sees it again.
pub(super) fn readable(raw: &str) -> Cow<'_, str> {
    if !raw.contains('"') {
        return Cow::Borrowed(raw.split("//").next().unwrap());
    }
    let mut out = String::new();
    let mut rest = raw;
    loop {
        let code = rest.split("//").next().unwrap();
        let Some(open) = code.find('"') else {
            out.push_str(code);
            return Cow::Owned(out);
        };
        out.push_str(&rest[..=open]);
        rest = &rest[open + 1..];
        // The closing quote is the first one that also ends its argument.
        let close = rest.match_indices('"').map(|(at, _)| at).find(|at| {
            let next = rest[at + 1..].trim_start().chars().next();
            matches!(next, None | Some(',' | ')'))
        });
        if let Some(close) = close {
            let hide = |c: char| match MARKS.contains(c) {
                true => char::from_u32(HIDDEN + c as u32).unwrap(),
                false => c,
            };
            out.extend(rest[..close].chars().map(hide));
            out.push('"');
            rest = &rest[close + 1..];
        }
    }
}
/// The quoted text as written.
pub(crate) fn reveal(text: &str) -> String {
    let show = |c: char| (c as u32).checked_sub(HIDDEN).and_then(char::from_u32);
    text.chars()
        .map(|c| show(c).filter(|&c| MARKS.contains(c)).unwrap_or(c))
        .collect()
}

pub(super) fn statements(source: &str) -> Result<Vec<Statement>> {
    scan(source, false)
}
/// Statements of a script that failed. One with a wrong bracket ends where
/// the next declaration, member or closing brace begins.
pub(super) fn survey(source: &str) -> Result<Vec<Statement>> {
    scan(source, true)
}
fn begins(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or("");
    let named = words
        .next()
        .is_some_and(|w| w == "=" || valid_name(w.split('(').next().unwrap()));
    text == "}"
        || valid_name(first) && text[first.len()..].trim_start().starts_with('=')
        || named
            && (survey::declares(first)
                || matches!(
                    first,
                    "mechanism" | "finish" | "group" | "stack" | "assert" | "cast" | "override"
                ))
}
fn scan(source: &str, lenient: bool) -> Result<Vec<Statement>> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("source exceeds 1 MiB".into());
    }
    let mut out: Vec<Statement> = Vec::new();
    let mut versioned = false;
    let mut stack = vec![];
    // Set after a wrong bracket, with the list braces still open around it.
    let mut skipping = None;
    for (i, raw) in source.lines().enumerate() {
        let line = readable(raw);
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        // Check the header before scanning any newer syntax. Leave its source
        // in the untouched range between statements when applying edits.
        if out.len() <= 1 && stack.is_empty() && text.split_whitespace().next() == Some("language")
        {
            let first = out.first().and_then(|s| s.code.split_whitespace().next());
            if versioned || first != Some("design") {
                return Err(format!("line {}: {LANGUAGE_POSITION}", i + 1));
            }
            check_language(text["language".len()..].trim(), i + 1)?;
            versioned = true;
            continue;
        }
        if lenient && (skipping.is_some() || !stack.is_empty()) && begins(text) {
            let braces = skipping.unwrap_or_else(|| stack.iter().filter(|&&c| c == '}').count());
            if text == "}" && braces > 0 {
                if skipping.is_some() || stack.last() != Some(&'}') {
                    skipping = (braces > 1).then_some(braces - 1);
                    if let (Some(c), Some(prev)) = (stack.last(), out.last_mut()) {
                        prev.fault = Some((prev.first, format!("expected {c}")));
                    }
                    stack.clear();
                    continue;
                }
            } else {
                if let (Some(c), Some(prev)) = (stack.last(), out.last_mut()) {
                    prev.fault = Some((prev.first, format!("expected {c}")));
                }
                stack.clear();
                skipping = None;
            }
        }
        if skipping.is_some() {
            continue;
        }
        // No statement starts with a point, a number or a key. An opening
        // bracket is missing before it.
        let keyed = text.split_whitespace().next().unwrap().contains(':');
        let stray =
            lenient && (keyed || !text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '}'));
        let continuation = stack.is_empty()
            && out.last().is_some_and(|prev| {
                prev.code.split_whitespace().next() == Some("profile")
                    && (text.starts_with('+')
                        || (prev.code.ends_with(['=', '+'])
                            && (text.starts_with(['[', '@']) || text.starts_with("rounded"))))
            });
        if stack.is_empty() && !continuation && !stray && !text.starts_with("|>") {
            out.push(Statement {
                first: i + 1,
                end: i + 1,
                code: String::new(),
                fault: None,
            });
        }
        let stmt = out.last_mut().ok_or("expected a statement before |>")?;
        if !stmt.code.is_empty() {
            stmt.code.push(' ')
        }
        stmt.code.push_str(text);
        stmt.end = i + 1;
        if stmt.code == "}" {
            continue;
        }
        let delimiters = if stmt.opens() {
            &text[..text.len() - 1]
        } else {
            text
        };
        for (at, c) in delimiters.char_indices() {
            match c {
                '(' => stack.push(')'),
                '[' => stack.push(']'),
                '{' => stack.push('}'),
                ')' | ']' | '}' if stack.last() != Some(&c) => {
                    if !lenient {
                        return Err(format!("line {}: unexpected {c}", i + 1));
                    }
                    stmt.fault = Some((i + 1, format!("unexpected {c}")));
                    let rest = &delimiters[at..];
                    let braces = stack.iter().filter(|&&c| c == '}').count();
                    let after = rest.matches('{').count();
                    skipping = Some((braces + after).saturating_sub(rest.matches('}').count()));
                    stack.clear();
                    break;
                }
                ')' | ']' | '}' => drop(stack.pop()),
                _ => {}
            }
            if stack.len() > 64 {
                return Err(format!("line {}: too deeply nested", i + 1));
            }
        }
    }
    if let (Some(c), Some(stmt)) = (stack.last(), out.last_mut()) {
        if !lenient {
            return Err(format!("line {}: expected {c}", stmt.first));
        }
        stmt.fault = Some((stmt.first, format!("expected {c}")));
    }
    Ok(out)
}

// Only explicit keys accept individual placement edits. Generated domains
// and constrained rows have a single owner, their generating rule.
fn move_sites(name: &str, at: &str, pending: &mut BTreeMap<&str, &str>) -> Result<Option<String>> {
    if !at.starts_with('{') {
        return Ok(None);
    }
    let mut changed = false;
    let mut fields = vec![];
    for (key, old) in assembly::entries(at)? {
        let position = match pending.remove(format!("{name}.{key}.at").as_str()) {
            Some(new) => {
                let parts = split(new, ',')?;
                if parts.len() != 1 || !new.trim().starts_with('(') || !new.trim().ends_with(')') {
                    return Err(format!("{name}.{key}.at requires a single (x,y,z)"));
                }
                changed = true;
                new
            }
            None => old,
        };
        fields.push(format!("{key}:{position}"));
    }
    Ok(changed.then(|| format!("{{{}}}", fields.join(", "))))
}
/// The source with some fields replaced, before it is parsed or built.
pub fn apply(source: &str, settings: &Overrides) -> Result<String> {
    if settings.is_empty() {
        return Ok(source.to_owned());
    }
    let mut pending = BTreeMap::new();
    let mut bytes = 0;
    let mut moved_groups = BTreeSet::new();
    for (key, value) in settings {
        bytes += key.len() + value.len();
        if bytes > 262144
            || value.contains(['\n', '\r'])
            || value.contains("//")
            || value.trim().is_empty()
        {
            return Err(format!("invalid override {key}"));
        }
        if let Some((group, _)) = key.strip_suffix(".at").and_then(|s| s.split_once('.')) {
            moved_groups.insert(group);
        }
        pending.insert(key.as_str(), value.as_str());
    }
    let lines: Vec<_> = source.split_inclusive('\n').collect();
    let newline = |line: &str| if line.ends_with("\r\n") { "\r\n" } else { "\n" };
    let mut cursor = 0;
    let mut out = String::new();
    let mut stages = BTreeSet::new();
    let mut scope = None;
    let mut component = false;
    for stmt in statements(source)? {
        let code = &stmt.code;
        let mut words = code.split_whitespace();
        let kind = words.next().unwrap();
        let second = words.next().unwrap_or("");
        let replacement = if kind == "}" {
            stages.clear();
            scope = None;
            component = false;
            None
        } else if component {
            None
        } else if matches!(kind, "component" | "material" | "each" | "mechanism") {
            component = true;
            None
        } else if let Some(ref name) = scope {
            if (kind == CUT.name || kind == FILLET.name)
                && !stages.insert(kind.to_owned())
                && settings.contains_key(&format!("{name}.{kind}"))
            {
                return Err(format!(
                    "multiple {kind} stages, edit a named dimension instead"
                ));
            }
            pending
                .remove(format!("{name}.{kind}").as_str())
                .map(|v| format!("{kind} {v}"))
        } else if matches!(kind, "length" | "param") {
            let label = second.split('=').next().unwrap();
            pending
                .remove(label)
                .map(|v| format!("{kind} {label} = {v}"))
        } else if kind == "instances" {
            let (left, right) = code
                .split_once('=')
                .ok_or("expected instances assignment")?;
            let name = left
                .split_whitespace()
                .nth(1)
                .ok_or("missing instances name")?;
            let pos = pending.remove(format!("{name}.at").as_str());
            let args = pending.remove(format!("{name}.args").as_str());
            let (callee, params, grouped, at) = assembly::invocation(right)?;
            if at.starts_with('@') && (pos.is_some() || moved_groups.contains(name)) {
                return Err(format!("{name} uses a shared layout. Edit its driving dimensions to move matching features together"));
            }
            let modifier = if grouped { " grouped" } else { "" };
            let moved = if moved_groups.contains(name) {
                move_sites(name, at, &mut pending)?
            } else {
                None
            };
            if pos.is_some() && moved.is_some() {
                return Err(format!("conflicting edits to {name}.at and a site"));
            }
            let pos = pos.or(moved.as_deref());
            if pos.is_some() || args.is_some() {
                Some(format!(
                    "instances {name} = {callee}({}){modifier} at {}",
                    args.unwrap_or(params),
                    pos.unwrap_or(at)
                ))
            } else {
                None
            }
        } else if kind == "override" {
            let (target, _) = assembly::appearance(code[kind.len()..].trim())?;
            pending
                .remove(format!("{target}.color").as_str())
                .map(|v| color_line(target, v))
        } else {
            if OPS.iter().any(|op| op.name == kind) {
                scope = Some(second.to_owned())
            }
            None
        };
        if let Some(new) = replacement {
            out.extend(lines[cursor..stmt.first - 1].iter().copied());
            let line = lines[stmt.first - 1];
            out.push_str(&line[..line.len() - line.trim_start().len()]);
            out.push_str(&new);
            for raw in &lines[stmt.first - 1..stmt.end] {
                if let Some((_, comment)) = raw.split_once("//") {
                    out.push_str(" //");
                    out.push_str(comment.trim_end());
                }
            }
            out.push_str(newline(lines[stmt.end - 1]));
            cursor = stmt.end;
        }
    }
    out.extend(lines[cursor..].iter().copied());
    for (key, v) in pending {
        let path = key
            .strip_suffix(".color")
            .filter(|s| s.split('.').count() == 3 && s.split('.').all(valid_name));
        let Some(path) = path else {
            return Err(format!("unknown override {key}"));
        };
        if v == "inherit" {
            return Err(format!("unknown override {key}"));
        }
        let ending = newline(lines.first().copied().unwrap_or_default());
        if !out.ends_with('\n') {
            out.push_str(ending);
        }
        out.push_str(&color_line(path, v));
        out.push_str(ending);
    }
    Ok(out)
}
fn color_line(path: &str, v: &str) -> String {
    if v == "inherit" {
        String::new()
    } else {
        format!("override {path} {{ color {v} }}")
    }
}
