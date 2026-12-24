use super::*;

pub(super) struct Statement {
    pub first: usize,
    end: usize,
    pub code: String,
}
pub(super) fn statements(source: &str) -> Result<Vec<Statement>> {
    if source.len() > 262144 {
        return Err("source exceeds 256 KiB".into());
    }
    let mut out: Vec<Statement> = Vec::new();
    let mut stack = vec![];
    for (i, raw) in source.lines().enumerate() {
        let text = raw.split("//").next().unwrap().trim();
        if text.is_empty() {
            continue;
        }
        let continuation = stack.is_empty()
            && out.last().is_some_and(|prev| {
                prev.code.split_whitespace().next() == Some("profile")
                    && (text.starts_with('+')
                        || (prev.code.ends_with(['=', '+'])
                            && (text.starts_with(['[', '@']) || text.starts_with("rounded"))))
            });
        if stack.is_empty() && !continuation && !text.starts_with("|>") {
            out.push(Statement {
                first: i + 1,
                end: i + 1,
                code: String::new(),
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
        let block = stmt.code.ends_with('{')
            && !stmt.code.starts_with("instances ")
            && !stmt.code.starts_with("instances\t");
        let delimiters = if block { &text[..text.len() - 1] } else { text };
        for c in delimiters.chars() {
            match c {
                '(' => stack.push(')'),
                '[' => stack.push(']'),
                '{' => stack.push('}'),
                ')' | ']' | '}' if stack.pop() != Some(c) => {
                    return Err(format!("line {}: unexpected {c}", i + 1))
                }
                _ => {}
            }
            if stack.len() > 64 {
                return Err(format!("line {}: too deeply nested", i + 1));
            }
        }
    }
    if let Some(c) = stack.last() {
        return Err(format!("line {}: expected {c}", out.last().unwrap().first));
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
pub(crate) fn apply(source: &str, settings: &Overrides) -> Result<String> {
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
        } else if matches!(kind, "component" | "material") {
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
            out.push('\n');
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
        if !out.ends_with('\n') {
            out.push('\n')
        }
        out.push_str(&color_line(path, v));
        out.push('\n');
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
