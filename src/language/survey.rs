//! A failed script is read once more to list every independent problem.
//! Nothing here runs for a script that builds, or changes what is accepted.
use super::*;

/// The first problem ends a normal reading. A survey notes it and goes on.
#[derive(Default)]
pub(super) struct Reader {
    notes: Option<Notes>,
    /// Where a name was first used for a profile, and for anything else.
    first: BTreeMap<(String, bool), (String, usize)>,
    pub slack: Option<Rc<Slack>>,
}
#[derive(Default)]
struct Notes {
    problems: BTreeMap<usize, Vec<String>>,
    /// Parts and other names looked up once the whole script is read.
    lost: BTreeSet<String>,
    /// Lengths, profiles and other names looked up while a line is read.
    /// A line that could be read does not need any of them.
    values: BTreeSet<String>,
    /// Values declared twice. Which one is meant is not known.
    doubled: BTreeSet<String>,
    /// Defined names that something assembled from them cannot rely on.
    partial: BTreeSet<String>,
    /// Lines not checked because they use one of these names.
    waiting: BTreeSet<usize>,
    /// Names declared in a script with a wrong bracket, which can keep some
    /// of them from being read.
    named: BTreeSet<String>,
}
fn split_words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
}
/// Words outside quoted text.
fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split('"').step_by(2).flat_map(split_words)
}
/// The words in a statement that can refer to a name declared elsewhere.
/// Operations, fields, keys and the statement's own keyword cannot.
fn references(code: &str) -> impl Iterator<Item = &str> {
    code.lines().flat_map(|line| {
        let start = line.as_ptr() as usize;
        words(line).filter(move |word| {
            let at = word.as_ptr() as usize - start;
            let (before, after) = (&line[..at], &line[at + word.len()..]);
            let before = before.trim_end();
            if before.is_empty() {
                return !(after.is_empty() || after.starts_with([' ', '\t', '=', '(', ':']));
            }
            // Only a profile and the component of new instances are called by name.
            // A field can list a name and then a value in brackets, with a space.
            let called = before.ends_with('@')
                || before.ends_with('=') && line.trim_start().starts_with("instances ");
            let key = after.trim_start().starts_with(':');
            !(before.ends_with('.') || key || after.starts_with('(') && !called)
        })
    })
}
/// The name an error could not find. An unknown field or operation is none.
fn missing(text: &str) -> &str {
    let Some((_, rest)) = text.split_once("unknown ") else {
        return "";
    };
    let end = rest.find([',', ' ']).map_or(0, |i| i + 1);
    let (kind, name) = rest.split_at(end);
    let own = [" field ", " argument ", "function or "];
    if kind == "constructor " || own.iter().any(|w| rest.contains(w)) {
        return "";
    }
    name.split([',', ' '])
        .find(|w| !matches!(*w, "function" | "part" | "member"))
        .unwrap_or("")
}
/// Every name that some line of the source seems to declare.
fn named(source: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for line in source.lines().map(|l| l.split("//").next().unwrap()) {
        let parts: Vec<_> = line.split_whitespace().collect();
        let name = |word: &str| {
            let end = word.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            word[..end.unwrap_or(word.len())].to_owned()
        };
        // A member of a component has no keyword of its own.
        if let Some((left, _)) = line.split_once('=') {
            names.extend(left.split_whitespace().next_back().map(name));
        }
        for pair in parts.windows(2) {
            let kind = pair[0].trim_start_matches(|c: char| !c.is_ascii_alphabetic());
            if declares(kind) || matches!(kind, "group" | "stack" | "finish") {
                names.insert(name(pair[1]));
            }
        }
    }
    names.retain(|n| valid_name(n));
    names
}
impl Notes {
    fn add(&mut self, line: usize, text: String) {
        let list = self.problems.entry(line).or_default();
        if !list.contains(&text) {
            list.push(text)
        }
    }
    /// Whether a name is only unknown because its declaration was not read.
    fn hides(&self, text: &str) -> bool {
        split_words(missing(text)).any(|w| self.named.contains(w))
    }
    // An unknown name may only be the result of an earlier problem.
    fn judge(&mut self, line: usize, code: &str, text: String) {
        // The error of a line that needs an unread value names that value.
        let unread = |w: &str| {
            (self.values.contains(w) || self.lost.contains(w)) && split_words(&text).any(|t| t == w)
        };
        let hidden =
            self.hides(&text) || references(code).any(|w| unread(w) || self.partial.contains(w));
        // A wrong bracket is a mistake of its own.
        let bracket = ["expected )", "expected ]", "expected }"]
            .iter()
            .any(|e| text.ends_with(e));
        if hidden && !bracket {
            self.waiting.insert(line);
        } else {
            self.add(line, text)
        }
    }
    fn lose(&mut self, name: &str, kind: &str) {
        let names = if read_early(kind) {
            &mut self.values
        } else {
            &mut self.lost
        };
        names.insert(name.into());
    }
}
impl Reader {
    pub fn drafting(slack: Rc<Slack>) -> Self {
        Self {
            slack: Some(slack),
            ..Self::default()
        }
    }
    pub fn declare(&mut self, name: &str, kind: &str, line: usize) {
        self.first
            .entry((name.into(), kind == "profile"))
            .or_insert_with(|| (kind.into(), line));
    }
    pub fn duplicate(&mut self, name: &str, kind: &str, line: usize) -> Result<()> {
        let mut text = format!("duplicate name {name}");
        let used = |profile| self.first.get(&(name.to_owned(), profile));
        let same = used(kind == "profile");
        let other = used(kind != "profile");
        // Only a profile is read as @name, so a draft can tell it from one other
        // use of the name. Two of the same sort would replace each other.
        let apart = same.is_none()
            && other.is_some_and(|(before, _)| before != "layout" && kind != "layout");
        if let Some((kind, line)) = same.or(other) {
            text.push_str(&format!(
                ". Line {line} already uses it for a {kind}. Choose another name"
            ));
        }
        if let Some(slack) = self.slack.as_ref().filter(|_| apart) {
            slack
                .notes
                .borrow_mut()
                .push(format!("line {line}: {text}. This draft keeps both"));
            return Ok(());
        }
        let Some(notes) = &mut self.notes else {
            return Err(text);
        };
        if !apart {
            notes.partial.insert(name.into());
            if read_early(kind) {
                notes.doubled.insert(name.into());
            }
        }
        notes.add(line, format!("line {line}: {text}"));
        Ok(())
    }
    /// A bad field or member leaves its neighbors readable.
    pub fn within(&mut self, name: &str, line: usize, code: &str, e: String) -> Result<()> {
        let Some(notes) = &mut self.notes else {
            return Err(e);
        };
        notes.judge(line, code, format!("line {line}: {e}"));
        notes.partial.insert(name.into());
        Ok(())
    }
    pub fn lose(&mut self, name: &str, kind: &str) {
        if let Some(notes) = &mut self.notes {
            notes.lose(name, kind);
        }
    }
    /// Continue after the statement that failed, including its whole block.
    pub fn resume<'a>(
        &mut self,
        lines: &'a [edit::Statement],
        it: &mut std::slice::Iter<'a, edit::Statement>,
        line: usize,
        e: String,
    ) -> Result<()> {
        let text = format!("line {line}: {e}");
        let Some(notes) = &mut self.notes else {
            return Err(text);
        };
        let read = lines.len() - it.len();
        let at = lines[..read].iter().rposition(|s| s.first <= line);
        let Some(mut at) = at.filter(|_| read > 0) else {
            return Err(text);
        };
        // Step back from a field or brace to the statement that opened the block.
        let open = lines[..=at].iter().rposition(edit::Statement::opens);
        if let Some(i) = open.filter(|&i| closing(lines, i) >= at) {
            at = i;
        }
        let end = closing(lines, at);
        let block = &lines[at..end.max(at + 1).min(lines.len())];
        let code = block.iter().map(|s| s.code.as_str()).collect::<Vec<_>>();
        notes.judge(line, &code.join("\n"), text);
        // Later lines may use a name from anything skipped here.
        for (i, code) in code.into_iter().enumerate() {
            let mut parts = words(code);
            if let (Some(kind), Some(name)) = (parts.next(), parts.next()) {
                if (i == 0 || code.contains('=')) && declares(kind) && valid_name(name) {
                    notes.lose(name, kind);
                }
            }
        }
        let next = if lines.get(end).is_some_and(|s| s.code == "}") {
            end + 1
        } else {
            end.max(at + 1)
        };
        *it = lines[next.min(lines.len())..].iter();
        Ok(())
    }
}
pub(super) fn declares(kind: &str) -> bool {
    read_early(kind)
        || matches!(kind, "part" | "instances" | "label")
        || OPS.iter().any(|op| op.name == kind)
}
/// Declarations that later lines look up at once, while they are read.
fn read_early(kind: &str) -> bool {
    matches!(
        kind,
        "length" | "param" | "profile" | "solid" | "component" | "layout" | "material"
    )
}
// The brace that ends a block, or the next block when that brace is missing.
fn closing(lines: &[edit::Statement], at: usize) -> usize {
    if !lines[at].opens() {
        return at;
    }
    let rest = &lines[at + 1..];
    let end = rest.iter().position(|s| s.code == "}" || s.opens());
    at + 1 + end.unwrap_or(rest.len())
}

/// Every name a feature relies on, its own included.
fn relies<'a>(lines: &'a [edit::Statement], f: &'a Feature) -> BTreeSet<&'a str> {
    let i = lines.iter().position(|s| s.first == f.line).unwrap_or(0);
    lines[i..closing(lines, i).max(i + 1).min(lines.len())]
        .iter()
        .flat_map(|s| references(&s.code))
        .chain([f.name.as_str()])
        .collect()
}

/// All independent problems of a script that failed with `error`, by line.
pub(crate) fn explain(source: &str, error: String, draft: bool) -> String {
    // A wrong bracket is found again below, often closer to its cause.
    let balanced = edit::statements(source);
    let bracket = balanced.is_err();
    let Ok(lines) = balanced.or_else(|_| edit::survey(source)) else {
        return error;
    };
    let mut reader = Reader {
        notes: Some(Notes {
            named: if bracket {
                named(source)
            } else {
                BTreeSet::new()
            },
            ..Notes::default()
        }),
        slack: draft.then(Rc::default),
        ..Reader::default()
    };
    let Ok(design) = read(&lines, &mut |_| {}, &mut reader) else {
        return error;
    };
    let mut notes = reader.notes.unwrap();
    // Whatever is derived from a doubled value is as unclear. Values are
    // declared before their use, so one pass finds them all.
    for (i, s) in lines.iter().enumerate() {
        let mut head = words(&s.code);
        if let Some((_, name)) = head.next().filter(|k| read_early(k)).zip(head.next()) {
            let body = &lines[i..closing(&lines, i).max(i + 1).min(lines.len())];
            let mut used = body.iter().flat_map(|s| references(&s.code));
            if used.any(|w| w != name && notes.doubled.contains(w)) {
                notes.doubled.insert(name.into());
            }
        }
    }
    let doubled = std::mem::take(&mut notes.doubled);
    notes.lost.extend(doubled);
    // A component read only in part may lack what its instances refer to.
    let doubtful = notes.partial.clone();
    let mut seen = BTreeSet::new();
    let features: Vec<_> = design
        .features
        .iter()
        .filter(|f| seen.insert(&f.name))
        .map(|f| (f, relies(&lines, f)))
        .collect();

    // Whatever is placed on or made from a feature that waits has to wait too.
    loop {
        let known = notes.lost.len();
        for (f, uses) in &features {
            if uses.iter().any(|&w| notes.lost.contains(w)) {
                notes.lost.insert(f.name.clone());
            }
        }
        if notes.lost.len() == known {
            break;
        }
    }

    // Solids first. Each one depends only on its own dimensions.
    let mut solids: Vec<_> = features
        .iter()
        .filter(|(f, uses)| {
            let local = matches!(
                f.op,
                Operation::Part(_)
                    | Operation::Instances(_)
                    | Operation::Row(_)
                    | Operation::Material(_)
                    | Operation::Finish { .. }
            );
            local && !uses.iter().any(|&w| notes.lost.contains(w))
        })
        .collect();
    let check =
        |notes: &mut Notes, features: &[&(&Feature, BTreeSet<&str>)], whole: bool| -> Vec<usize> {
            let mut design = Design {
                name: design.name.clone(),
                features: features.iter().map(|(f, _)| (*f).clone()).collect(),
            };
            let result = if draft {
                crate::draft::evaluate(&mut design, &mut vec![])
            } else {
                crate::eval::evaluate(&design)
            };
            let Err(text) = result else {
                return vec![];
            };
            let mut failed = vec![];
            for text in text.lines() {
                let line = text
                    .strip_prefix("line ")
                    .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
                    .and_then(|s| s.parse().ok());
                let owner = features.iter().find(|(f, _)| Some(f.line) == line);
                let Some((f, uses)) = owner else {
                    // A rule about the whole design has no line of its own.
                    if whole {
                        notes.add(usize::MAX, text.into());
                    }
                    continue;
                };
                failed.push(f.line);
                notes.partial.insert(f.name.clone());
                let doubt = uses.iter().any(|&w| doubtful.contains(w));
                if notes.hides(text) || doubt && text.contains("unknown") {
                    notes.waiting.insert(f.line);
                } else {
                    notes.add(f.line, text.into());
                }
            }
            failed
        };
    while !solids.is_empty() {
        let failed = check(&mut notes, &solids, false);
        // Evaluation stops after a few problems. Go on without those.
        if failed.len() < 8 {
            break;
        }
        solids.retain(|(f, _)| !failed.contains(&f.line));
    }

    // Then whatever is assembled only from sound parts.
    for _ in 0..8 {
        let mut unsure: BTreeSet<String> = notes.lost.union(&notes.partial).cloned().collect();
        loop {
            let before = unsure.len();
            for (f, uses) in &features {
                if uses.iter().any(|&w| unsure.contains(w)) {
                    unsure.insert(f.name.clone());
                    // Its members no longer have a known position.
                    if let Operation::Group(g) = &f.op {
                        let owners = g.members.iter().filter_map(|m| m.split('.').next());
                        unsure.extend(owners.map(str::to_owned));
                    }
                }
            }
            if unsure.len() == before {
                break;
            }
        }
        let (rest, whole): (Vec<_>, Vec<_>) = features
            .iter()
            .partition(|(_, uses)| uses.iter().any(|&w| unsure.contains(w)));
        for (f, _) in rest {
            if !notes.problems.contains_key(&f.line)
                && !solids.iter().any(|(s, _)| std::ptr::eq(*s, *f))
            {
                notes.waiting.insert(f.line);
            }
        }
        let solid = |f: &Feature| matches!(f.op, Operation::Part(_) | Operation::Instances(_));
        if !whole.iter().any(|(f, _)| solid(f)) || check(&mut notes, &whole, true).is_empty() {
            break;
        }
    }
    notes.report((!bracket).then_some(error))
}

impl Notes {
    fn report(mut self, error: Option<String>) -> String {
        const MOST: usize = 24;
        let mut found: Vec<_> = std::mem::take(&mut self.problems)
            .into_values()
            .flatten()
            .collect();
        // Never lose the problem that stopped the build.
        if let Some(error) = error {
            let same = |f: &String| error.starts_with(f.as_str()) || f.starts_with(&error);
            if !found.iter().any(same) {
                found.insert(0, error);
            }
        }
        if found.len() > MOST {
            let more = found.len() - MOST;
            found.truncate(MOST);
            found.push(format!("{more} more problems follow"));
        }
        if !self.waiting.is_empty() {
            let lines: Vec<_> = self.waiting.iter().map(usize::to_string).collect();
            found.push(format!(
                "Not checked yet, because of the problems above: line {}",
                lines.join(", ")
            ));
        }
        found.join("\n")
    }
}
