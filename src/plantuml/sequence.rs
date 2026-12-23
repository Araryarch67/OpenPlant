//! Sequence diagrams edited in place: PlantUML's picture says where every
//! participant, message, fragment and note is and which source line it came
//! from; each edit rewrites those lines and PlantUML draws the result.

use super::lexicon::find_arrow;
use crate::services::renderer::group_box;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Participant,
    /// Names of the two ends ("" for the edge of the diagram).
    Message(String, String),
    /// Last line, and where it closes in the picture.
    Fragment(usize, f32),
    Else,
    Note,
}

/// One thing in the picture and the source line that made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub line: usize,
    pub kind: Kind,
    /// Participant's name in the source.
    pub key: String,
    /// x, y, w, h. A participant is drawn at the top and at the bottom.
    pub rects: Vec<[f32; 4]>,
    /// A participant's lifeline x, anything else's y.
    pub at: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Sequence {
    pub text: String,
    pub items: Vec<Item>,
}

/// New text and the line to select in it.
pub type Edit = Result<(String, usize), &'static str>;

const BOXED: &str = "Participants in a box can only be rearranged in the PlantUML text.";

macro_rules! re {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}
re!(
    DECL,
    r#"^\s*(?:create\s+)?(participant|actor|boundary|control|entity|database|collections|queue)\s+(.*)$"#
);
re!(SVG_G, r#"(?s)<g class="([a-z -]+)"([^>]*)>(.*?)</g>"#);
re!(SVG_ATTR, r#"([\w-]+)="([^"]*)""#);
re!(SVG_TEXT, r"<text([^>]*)>([^<]*)</text>");
re!(SVG_FRAME, r#"<rect ([^>]*fill="none"[^>]*)/>"#);
re!(NOTE, r"^\s*[hr]?note\s+(left|right|over|across)\b([^:]*)(?::(.*))?$");

const OPENS: [&str; 7] = ["alt", "opt", "loop", "par", "break", "critical", "group"];

fn word(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

/// How a line changes the fragment nesting.
fn step(line: &str) -> i32 {
    OPENS.contains(&word(line)) as i32 - (line.trim() == "end") as i32
}

fn indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// A name as written where it is used.
fn token(key: &str) -> String {
    if key.chars().all(|c| c.is_alphanumeric() || c == '_') {
        key.to_string()
    } else {
        format!("\"{key}\"")
    }
}

/// Text that stays on its line and inside its quotes.
fn clean(s: &str) -> String {
    s.trim().replace("\r\n", "\\n").replace('\n', "\\n")
}

/// Does `line` name participant `key`?
fn names(line: &str, key: &str) -> bool {
    let quoted = format!("\"{key}\"");
    line.contains(&quoted)
        || line
            .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '@'))
            .any(|w| w == key)
}

/// Byte offset of the `:` before a line's text.
fn colon(line: &str) -> Option<usize> {
    let mut quoted = false;
    line.char_indices().find_map(|(i, c)| {
        quoted ^= c == '"';
        (c == ':' && !quoted).then_some(i)
    })
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace('\u{a0}', " ")
        .replace("&#160;", " ")
        .replace("&amp;", "&")
}

impl Sequence {
    /// `None` when `svg` is not a sequence diagram, or its lines can't be
    /// traced back to `text` (preprocessor, block comments).
    pub fn read(text: &str, svg: &str) -> Option<Self> {
        if !svg.contains(r#"data-diagram-type="SEQUENCE""#) {
            return None;
        }
        let lines: Vec<&str> = text.lines().collect();
        let odd = |l: &&str| l.trim_start().starts_with('!') || l.contains("/'") || l.ends_with('\\');
        if lines.iter().any(odd) {
            return None;
        }
        let first = lines.iter().position(|l| l.trim_start().starts_with("@startuml"))?;
        let mut items: Vec<Item> = vec![];
        let mut uids: HashMap<String, String> = HashMap::new();
        for g in SVG_G.captures_iter(svg) {
            let a: HashMap<&str, &str> = SVG_ATTR
                .captures_iter(g.get(2).unwrap().as_str())
                .map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
                .collect();
            let Some(n) = a.get("data-source-line").and_then(|n| n.parse::<usize>().ok()) else {
                continue;
            };
            let line = first + n;
            let Some(rect) = group_box(&g[0]) else { continue };
            let class = &g[1];
            if class.starts_with("participant ") {
                let key = unescape(a.get("data-qualified-name").copied().unwrap_or(""));
                if !lines.get(line).is_some_and(|l| names(l, &key)) {
                    continue;
                }
                if let Some(it) = items.iter_mut().find(|i| i.key == key) {
                    it.rects.push(rect);
                    continue;
                }
                uids.insert(a.get("data-entity-uid").unwrap_or(&"").to_string(), key.clone());
                items.push(Item {
                    line,
                    kind: Kind::Participant,
                    key,
                    at: rect[0] + rect[2] / 2.0,
                    rects: vec![rect],
                });
            } else if class == "message" {
                let is_message = lines
                    .get(line)
                    .is_some_and(|l| find_message(l) || word(l) == "return");
                if !is_message {
                    continue;
                }
                let end = |k: &str| a.get(k).and_then(|u| uids.get(*u)).cloned().unwrap_or_default();
                items.push(Item {
                    line,
                    kind: Kind::Message(end("data-entity-1"), end("data-entity-2")),
                    key: String::new(),
                    at: message_y(&g[3]).unwrap_or(rect[1] + rect[3]),
                    rects: vec![rect],
                });
            }
        }
        read_labels(&lines, svg, &mut items);
        // Participants left to right, then everything else as written.
        items.sort_by(|a, b| match (&a.kind, &b.kind) {
            (Kind::Participant, Kind::Participant) => a.at.total_cmp(&b.at),
            (x, y) => (*x != Kind::Participant, a.line).cmp(&(*y != Kind::Participant, b.line)),
        });
        Some(Self {
            text: text.to_string(),
            items,
        })
    }

    /// What `line` draws. A message can also introduce its participants:
    /// `key` names one of them, "" is the message itself.
    pub fn item(&self, line: usize, key: &str) -> Option<&Item> {
        let mut on = self.items.iter().filter(|i| i.line == line);
        on.clone().find(|i| i.key == key).or_else(|| on.next())
    }

    /// Left to right. Two undeclared ones may share a line.
    pub fn participants(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.kind == Kind::Participant)
    }

    pub fn participant(&self, key: &str) -> Option<&Item> {
        self.participants().find(|i| i.key == key)
    }

    /// The participant whose lifeline is nearest to `x`.
    pub fn nearest(&self, x: f32) -> Option<&Item> {
        self.participants()
            .min_by(|a, b| (a.at - x).abs().total_cmp(&(b.at - x).abs()))
    }

    /// What is drawn at (x, y): participant heads, then the smallest.
    pub fn hit(&self, x: f32, y: f32) -> Option<&Item> {
        const PAD: f32 = 4.0;
        let area = |i: &Item| i.rects[0][2] * i.rects[0][3];
        self.items
            .iter()
            .filter(|i| {
                i.rects.iter().any(|r| {
                    x >= r[0] - PAD
                        && x <= r[0] + r[2] + PAD
                        && y >= r[1] - PAD
                        && y <= r[1] + r[3] + PAD
                })
            })
            .min_by(|a, b| area(a).total_cmp(&area(b)))
    }

    fn lines(&self) -> Vec<String> {
        self.text.lines().map(String::from).collect()
    }

    /// A message or note, with the notes pinned to it: `[start, end)`.
    fn block(&self, line: usize) -> (usize, usize) {
        let lines: Vec<&str> = self.text.lines().collect();
        let mut end = note_end(&lines, line);
        // `note right : ...` without `of` belongs to the message above it.
        while !is_note(lines[line]) && lines.get(end).is_some_and(|l| pinned(l)) {
            end = note_end(&lines, end);
        }
        (line, end)
    }

    /// Everything on the way down the picture: (y, line to insert after it
    /// at, indent there).
    fn stops(&self) -> Vec<(f32, usize, String)> {
        let lines = self.lines();
        let mut out = vec![];
        for i in &self.items {
            let ind = indent(&lines[i.line]).to_string();
            let inside = format!("{ind}  ");
            match i.kind {
                Kind::Participant => {}
                Kind::Message(..) | Kind::Note => out.push((i.at, self.block(i.line).1, ind)),
                Kind::Else => out.push((i.at, i.line + 1, inside)),
                Kind::Fragment(end, y) => {
                    out.push((i.at, i.line + 1, inside));
                    out.push((y, end + 1, ind));
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// First line that draws something below the participants.
    fn body(&self) -> usize {
        let is_event = |i: &&Item| i.kind != Kind::Participant;
        let first = self.items.iter().filter(is_event).map(|i| i.line).min();
        first.unwrap_or_else(|| self.end())
    }

    fn end(&self) -> usize {
        let is_end = |l: &str| l.trim_start().starts_with("@enduml");
        let n = self.text.lines().count();
        self.text.lines().position(is_end).unwrap_or(n)
    }

    /// Where something dropped at `y` goes: line and indent.
    fn slot(&self, y: f32) -> (usize, String) {
        let stops = self.stops();
        let above = stops.iter().rev().find(|s| s.0 <= y);
        above.map_or_else(|| (self.body(), String::new()), |s| (s.1, s.2.clone()))
    }

    pub fn add_message(&self, from: &str, to: &str, arrow: &str, y: f32) -> Edit {
        let (at, ind) = self.slot(y);
        let mut lines = self.lines();
        lines.insert(at, format!("{ind}{} {arrow} {} : message", token(from), token(to)));
        Ok((join(lines), at))
    }

    /// Rewrites the declarations to be `order` = (name, declaration).
    fn arrange(&self, order: Vec<(String, String)>) -> Result<String, &'static str> {
        let mut lines = self.lines();
        let body = self.body();
        let fixed = |l: &String| {
            word(l) == "box" || word(l) == "create" || (DECL.is_match(l) && l.ends_with('['))
        };
        if lines.iter().any(fixed) {
            return Err(BOXED);
        }
        let mut slots: Vec<usize> = (0..lines.len()).filter(|i| DECL.is_match(&lines[*i])).collect();
        while slots.last().is_some_and(|s| *s >= body) {
            lines.remove(slots.pop().unwrap());
        }
        let mut decls: Vec<String> = order.into_iter().map(|(_, d)| d).collect();
        let rest = decls.split_off(slots.len().min(decls.len()));
        let next = slots.last().map_or_else(|| body.min(lines.len()), |s| s + 1);
        for (slot, d) in slots.iter().zip(decls) {
            lines[*slot] = d;
        }
        lines.splice(next..next, rest);
        Ok(join(lines))
    }

    /// (name, declaration) of every participant, left to right.
    fn declared(&self) -> Vec<(String, String)> {
        let lines = self.lines();
        self.participants()
            .map(|p| {
                let decl = Some(&lines[p.line]).filter(|l| DECL.is_match(l));
                let new = || format!("participant {}", token(&p.key));
                (p.key.clone(), decl.cloned().unwrap_or_else(new))
            })
            .collect()
    }

    pub fn add_participant(&self, keyword: &str, x: f32) -> Edit {
        let name = keyword[..1].to_uppercase() + &keyword[1..];
        let free = |k: &String| !self.text.lines().any(|l| names(l, k));
        let key = (1..).map(|n| format!("{name}{n}")).find(free).unwrap();
        let decl = format!("{keyword} {key}");
        let mut order = self.declared();
        let at = self.participants().filter(|p| p.at < x).count();
        order.insert(at, (key, decl.clone()));
        let text = self.arrange(order).or_else(|_| {
            // Boxes keep their layout; the new one goes after everything.
            let mut lines = self.lines();
            let last = |l: &String| DECL.is_match(l) || l.trim() == "end box" || l.trim() == "]";
            let body = self.body();
            let at = lines[..body].iter().rposition(last).map_or(body, |i| i + 1);
            lines.insert(at, decl.clone());
            Ok::<_, &str>(join(lines))
        })?;
        let line = text.lines().position(|l| l == decl).unwrap_or(0);
        Ok((text, line))
    }

    /// Puts participant `key` where `x` is.
    pub fn move_participant(&self, key: &str, x: f32) -> Edit {
        let mut order = self.declared();
        let from = order.iter().position(|(k, _)| k == key).ok_or("")?;
        let it = order.remove(from);
        let decl = it.1.clone();
        let at = self.participants().filter(|p| p.key != key && p.at < x).count();
        order.insert(at, it);
        if at == from {
            return Ok((self.text.clone(), self.participant(key).ok_or("")?.line));
        }
        let text = self.arrange(order)?;
        let line = text.lines().position(|l| l == decl).unwrap_or(0);
        Ok((text, line))
    }

    /// Moves a message or a note to where `y` is.
    pub fn move_event(&self, line: usize, y: f32) -> Edit {
        let (a, b) = self.block(line);
        let stops = self.stops();
        // Its own place is not a stop.
        let stop = stops.iter().rev().find(|s| s.0 <= y && s.1 != b);
        let (mut at, ind) = stop.map_or_else(|| (self.body(), String::new()), |s| (s.1, s.2.clone()));
        if (a..=b).contains(&at) {
            return Ok((self.text.clone(), line));
        }
        let mut lines = self.lines();
        let old = indent(&lines[a]).to_string();
        let moved: Vec<String> = lines
            .drain(a..b)
            .map(|l| format!("{ind}{}", l.strip_prefix(&old).unwrap_or(&l)))
            .collect();
        if at > a {
            at -= b - a;
        }
        lines.splice(at..at, moved);
        Ok((join(lines), at))
    }

    /// Wraps what happens between `y0` and `y1` in a fragment.
    pub fn wrap(&self, keyword: &str, y0: f32, y1: f32) -> Edit {
        let is_event = |i: &&Item| matches!(i.kind, Kind::Message(..) | Kind::Note);
        let inside = |i: &&Item| {
            i.rects[0][1] <= y1.max(y0) && i.rects[0][1] + i.rects[0][3] >= y0.min(y1)
        };
        let hit: Vec<_> = self.items.iter().filter(is_event).filter(inside).collect();
        let a = hit.iter().map(|i| i.line).min().ok_or("Click a message, or drag over several.")?;
        let mut b = hit.iter().map(|i| self.block(i.line).1).max().unwrap_or(a);
        let mut a = a;
        // A fragment covered from its header to its last message comes along.
        for f in self.items.iter().filter(|i| i.at >= y0.min(y1)) {
            if let Kind::Fragment(end, _) = f.kind {
                let held = |i: &&Item| (f.line..end).contains(&i.line);
                let mut held = self.items.iter().filter(is_event).filter(held).peekable();
                if held.peek().is_some() && held.all(|i| inside(&i)) {
                    (a, b) = (a.min(f.line), b.max(end + 1));
                }
            }
        }
        let mut lines = self.lines();
        const CROSSES: &str = "A fragment can't cross the edge of another one.";
        let mut depth = 0;
        for l in &lines[a..b] {
            depth += step(l);
            if depth < 0 || (depth == 0 && word(l) == "else") {
                return Err(CROSSES);
            }
        }
        if depth != 0 {
            return Err(CROSSES);
        }
        let ind = indent(&lines[a]).to_string();
        for l in &mut lines[a..b] {
            l.insert_str(0, "  ");
        }
        let mut close = vec![format!("{ind}end")];
        if keyword == "alt" {
            close.insert(0, format!("{ind}else otherwise"));
        }
        lines.splice(b..b, close);
        lines.insert(a, format!("{ind}{keyword} condition"));
        Ok((join(lines), a))
    }

    pub fn add_note(&self, line: usize, key: &str) -> Edit {
        let mut lines = self.lines();
        let on = self.item(line, key).ok_or("")?;
        let (at, note) = match on.kind {
            Kind::Message(..) => {
                (line + 1, format!("{}note right : note", indent(&lines[line])))
            }
            Kind::Participant => (self.body(), format!("note over {} : note", token(key))),
            _ => return Err("Click a message or a participant to pin the note to."),
        };
        lines.insert(at, note);
        Ok((join(lines), at))
    }

    /// The text someone sees and edits.
    pub fn label(&self, it: &Item) -> String {
        let line = self.text.lines().nth(it.line).unwrap_or("");
        let shown = match it.kind {
            Kind::Participant => match DECL.captures(line) {
                Some(c) => {
                    let rest = c.get(2).unwrap().as_str();
                    match display(rest) {
                        Some((a, b)) => rest[a..b].to_string(),
                        None => it.key.clone(),
                    }
                }
                None => it.key.clone(),
            },
            Kind::Message(..) if word(line) == "return" => {
                line.trim_start().trim_start_matches("return").trim().into()
            }
            Kind::Message(..) => colon(line).map_or("", |i| line[i + 1..].trim()).into(),
            Kind::Note if colon(line).is_none() => {
                let lines: Vec<&str> = self.text.lines().collect();
                let end = note_end(&lines, it.line);
                let body: Vec<_> = lines[it.line + 1..end - 1].iter().map(|l| l.trim()).collect();
                body.join("\\n")
            }
            Kind::Note => colon(line).map_or("", |i| line[i + 1..].trim()).into(),
            _ => line.trim_start().split_once(' ').map_or("", |(_, t)| t.trim()).into(),
        };
        shown.replace("\\n", "\n")
    }

    pub fn set_label(&self, it: &Item, label: &str) -> Edit {
        let label = clean(label);
        let mut lines = self.lines();
        let line = lines[it.line].clone();
        let ind = indent(&line).to_string();
        let with_text = |line: &str| {
            let head = colon(line).map_or(line, |i| &line[..i]).trim_end();
            if label.is_empty() {
                head.to_string()
            } else {
                format!("{head} : {label}")
            }
        };
        match it.kind {
            Kind::Participant => {
                let label = label.replace('"', "'");
                if label.is_empty() {
                    return Err("A participant needs a name.");
                }
                let Some(c) = DECL.captures(&line) else {
                    if token(&it.key).starts_with('"') {
                        return Ok((self.rename_quoted(&it.key, &label), it.line));
                    }
                    let mut order = self.declared();
                    let decl = format!("participant \"{label}\" as {}", it.key);
                    if let Some(o) = order.iter_mut().find(|o| o.0 == it.key) {
                        o.1 = decl.clone();
                    }
                    let text = self.arrange(order)?;
                    let at = text.lines().position(|l| l == decl).unwrap_or(0);
                    return Ok((text, at));
                };
                let rest = c.get(2).unwrap();
                match display(rest.as_str()) {
                    Some((a, b)) if rest.as_str()[a..b] != it.key => {
                        let (a, b) = (rest.start() + a, rest.start() + b);
                        // Quotes already around it stay.
                        let quoted = line[..a].ends_with('"');
                        let new = if quoted { label } else { format!("\"{label}\"") };
                        lines[it.line].replace_range(a..b, &new);
                    }
                    Some(_) if rest.as_str().starts_with('"') => {
                        return Ok((self.rename_quoted(&it.key, &label), it.line));
                    }
                    _ => {
                        let at = rest.start();
                        let new = format!("\"{label}\" as {}", it.key);
                        lines[it.line].replace_range(at..at + it.key.len(), &new);
                    }
                }
            }
            Kind::Message(..) if word(&line) == "return" => {
                lines[it.line] = format!("{ind}return {label}").trim_end().to_string();
            }
            Kind::Message(..) => lines[it.line] = with_text(&line),
            Kind::Note => {
                if label.is_empty() {
                    return Err("A note needs text.");
                }
                let refs: Vec<&str> = self.text.lines().collect();
                let end = note_end(&refs, it.line);
                lines.splice(it.line..end, [with_text(&line)]);
            }
            _ => lines[it.line] = format!("{ind}{} {label}", word(&line)).trim_end().to_string(),
        }
        Ok((join(lines), it.line))
    }

    /// A quoted name without an alias is its own reference everywhere.
    fn rename_quoted(&self, key: &str, label: &str) -> String {
        self.text.replace(&format!("\"{key}\""), &format!("\"{label}\""))
    }

    pub fn delete(&self, it: &Item) -> Result<String, &'static str> {
        let refs: Vec<&str> = self.text.lines().collect();
        let mut gone = vec![false; refs.len()];
        let mut drop = |(a, b): (usize, usize)| gone[a..b.min(refs.len())].fill(true);
        match &it.kind {
            Kind::Participant => {
                if self.participants().count() < 2 {
                    return Err("A sequence diagram needs at least one participant.");
                }
                for i in &self.items {
                    if matches!(&i.kind, Kind::Message(a, b) if *a == it.key || *b == it.key) {
                        drop(self.block(i.line));
                    }
                }
                for (n, l) in refs.iter().enumerate() {
                    let head = &l[..colon(l).unwrap_or(l.len())];
                    let about = match word(l) {
                        "activate" | "deactivate" | "destroy" | "create" => true,
                        _ => DECL.is_match(l) || is_note(l),
                    };
                    if about && names(head, &it.key) && (!DECL.is_match(l) || n == it.line) {
                        drop((n, note_end(&refs, n)));
                    }
                }
            }
            Kind::Message(..) | Kind::Note => drop(self.block(it.line)),
            Kind::Else => drop((it.line, it.line + 1)),
            Kind::Fragment(end, _) => {
                // The frame goes, what is in it stays.
                drop((it.line, it.line + 1));
                drop((*end, *end + 1));
                let mut depth = 0;
                for (n, l) in refs.iter().enumerate().take(*end).skip(it.line + 1) {
                    if depth == 0 && word(l) == "else" {
                        drop((n, n + 1));
                    }
                    depth += step(l);
                }
            }
        }
        let keep = refs.iter().zip(gone).filter(|(_, g)| !g).map(|(l, _)| l.to_string());
        Ok(join(keep.collect()))
    }
}

fn join(lines: Vec<String>) -> String {
    lines.join("\n") + "\n"
}

/// `[start, end)` of the shown name in a declaration's tail: `"Name" as A`,
/// `A as "Name"`, `Name`.
fn display(rest: &str) -> Option<(usize, usize)> {
    if let Some(a) = rest.find('"') {
        let b = rest[a + 1..].find('"')?;
        return Some((a + 1, a + 1 + b));
    }
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some((0, end))
}

fn find_message(line: &str) -> bool {
    let head = &line[..colon(line).unwrap_or(line.len())];
    find_arrow(head).is_some() || ["->", "<-", "->>", "-\\", "-/", "/-", "\\-"].iter().any(|a| head.contains(a))
}

fn is_note(line: &str) -> bool {
    NOTE.is_match(line)
}

/// A note without a target sits at the message above it.
fn pinned(line: &str) -> bool {
    NOTE.captures(line).is_some_and(|c| {
        matches!(&c[1], "left" | "right") && !c[2].trim_start().starts_with("of ")
    })
}

/// Line after the note (or other single line) at `line`.
fn note_end(lines: &[&str], line: usize) -> usize {
    if is_note(lines[line]) && colon(lines[line]).is_none() {
        let close = |l: &&str| matches!(l.trim(), "end note" | "endnote" | "endhnote" | "endrnote");
        if let Some(n) = lines[line..].iter().position(close) {
            return line + n + 1;
        }
    }
    line + 1
}

/// y of a message's arrow.
fn message_y(group: &str) -> Option<f32> {
    let at = group.find("<line ")?;
    let a = SVG_ATTR.captures_iter(&group[at..]).find(|c| &c[1] == "y1")?;
    a[2].parse().ok()
}

/// Fragments and notes have no group of their own in the SVG: their texts
/// are matched, in order, with the lines that write them.
fn read_labels(lines: &[&str], svg: &str, items: &mut Vec<Item>) {
    let bare = SVG_G.replace_all(svg, "");
    let mut texts = SVG_TEXT
        .captures_iter(&bare)
        .filter_map(|c| Some((unescape(&c[2]), group_box(&c[0])?)))
        .collect::<Vec<_>>();
    let frames: Vec<[f32; 4]> = SVG_FRAME
        .captures_iter(&bare)
        .filter_map(|c| group_box(&c[0]))
        .collect();
    let mut take = |want: &str| {
        let i = texts.iter().position(|(t, _)| t.trim() == want.trim())?;
        Some(texts.drain(..=i).next_back()?.1)
    };
    let mut open: Vec<Option<usize>> = vec![];
    let mut n = 0;
    while n < lines.len() {
        let (line, w) = (lines[n], word(lines[n]));
        let rest = line.trim_start().strip_prefix(w).unwrap_or("").trim();
        let mut push = |kind: Kind, rect: [f32; 4]| {
            items.push(Item {
                line: n,
                kind,
                key: String::new(),
                at: rect[1],
                rects: vec![rect],
            });
            items.len() - 1
        };
        if OPENS.contains(&w) {
            let tag = take(if w == "group" && !rest.is_empty() {
                rest.split('[').next().unwrap_or(rest)
            } else {
                w
            });
            let cond = if w == "group" { None } else { take(&format!("[{rest}]")) };
            open.push(tag.map(|t| push(Kind::Fragment(n, t[1]), union(t, cond))));
        } else if w == "else" {
            if let Some(r) = take(&format!("[{rest}]")) {
                push(Kind::Else, r);
            }
        } else if line.trim() == "end" {
            if let Some(Some(i)) = open.pop() {
                let [x, y, ..] = items[i].rects[0];
                // The frame starts just above and left of its tag.
                let far = |f: &[f32; 4]| (x - f[0]).abs() + (y - f[1]).abs();
                let frame = frames.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                if let Some(f) = frame.filter(|f| far(f) < 40.0) {
                    items[i].kind = Kind::Fragment(n, f[1] + f[3]);
                }
            }
        } else if is_note(line) {
            let end = note_end(lines, n);
            let inline = colon(line).map(|i| line[i + 1..].split("\\n").collect::<Vec<_>>());
            let body = inline.unwrap_or_else(|| lines[n + 1..(end - 1).max(n + 1)].to_vec());
            let rects: Vec<_> = body.iter().filter_map(|t| take(t)).collect();
            if let Some(first) = rects.first() {
                let all = rects.iter().fold(*first, |a, b| union(a, Some(*b)));
                push(Kind::Note, all);
            }
            n = end;
            continue;
        }
        n += 1;
    }
    // A frame that never closed in the text can't be edited.
    let open: Vec<usize> = open.into_iter().flatten().collect();
    let mut i = 0;
    items.retain(|_| {
        i += 1;
        !open.contains(&(i - 1))
    });
}

fn union(a: [f32; 4], b: Option<[f32; 4]>) -> [f32; 4] {
    let Some(b) = b else { return a };
    let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
    let (r, l) = ((a[0] + a[2]).max(b[0] + b[2]), (a[1] + a[3]).max(b[1] + b[3]));
    [x, y, r - x, l - y]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::renderer::{installed_jar, render_svg};

    const TEXT: &str = "@startuml\nactor User\nparticipant \"Web App\" as App\n\nUser -> App : login(a: b)\nnote right : slow\nalt valid\n  App -> DB : find\n  DB --> App : user\nelse wrong\n  App --> User : error\nend\nnote over DB\n  two\n  lines\nend note\n@enduml\n";

    /// Every edit is redrawn by the real PlantUML and must show up there.
    #[test]
    fn edits_reach_plantuml() {
        let Some(jar) = installed_jar(&Default::default()) else { return };
        let read = |t: &str| {
            let svg = render_svg(&jar, t).unwrap_or_else(|e| panic!("{e}\n{t}"));
            Sequence::read(t, &svg).unwrap()
        };
        let keys = |s: &Sequence| s.participants().map(|p| p.key.clone()).collect::<Vec<_>>();
        let lines = |s: &Sequence| s.text.lines().map(String::from).collect::<Vec<_>>();
        let s = read(TEXT);
        assert_eq!(keys(&s), ["User", "App", "DB"]);
        let shown: Vec<_> = s.items.iter().map(|i| s.label(i)).collect();
        assert_eq!(
            shown,
            ["User", "Web App", "DB", "login(a: b)", "slow", "valid", "find", "user", "wrong", "error", "two\nlines"]
        );
        let by = |l: usize| s.item(l, "").unwrap().clone();

        // A message goes where it is dropped: inside `alt`, or after it.
        let (t, at) = s.add_message("User", "DB", "->", by(8).at + 2.0).unwrap();
        assert_eq!(lines(&read(&t))[at], "  User -> DB : message");
        assert_eq!(at, 9);
        let Kind::Fragment(11, bottom) = by(6).kind else { panic!("{:?}", by(6)) };
        assert_eq!(s.add_message("User", "User", "->>", bottom + 1.0).unwrap().1, 12);
        assert_eq!(s.add_message("User", "App", "->", 0.0).unwrap().1, 4);

        // Moving takes the pinned note along; crossing into `alt` indents.
        let (t, at) = s.move_event(4, by(7).at + 1.0).unwrap();
        assert_eq!(at, 6);
        assert_eq!(&lines(&read(&t))[4..8], ["alt valid", "  App -> DB : find", "  User -> App : login(a: b)", "  note right : slow"]);
        assert_eq!(s.move_event(4, by(4).at + 1.0).unwrap().0, s.text);

        // Participants: an undeclared one gets declared when order matters.
        let db = s.participant("DB").unwrap();
        let t = s.move_participant("DB", 0.0).unwrap().0;
        assert_eq!(keys(&read(&t)), ["DB", "User", "App"]);
        let t = s.set_label(db, "Main \"DB\"").unwrap().0;
        let r = read(&t);
        assert_eq!(keys(&r), ["User", "App", "DB"]);
        assert_eq!(r.label(r.participant("DB").unwrap()), "Main 'DB'");
        let t = s.set_label(&by(2), "Shop").unwrap().0;
        assert!(t.contains("participant \"Shop\" as App"));
        let t = s.set_label(&by(1), "The user").unwrap().0;
        assert!(t.contains("actor \"The user\" as User"));
        read(&t);
        let (t, _) = s.add_participant("queue", by(2).at - 1.0).unwrap();
        assert_eq!(keys(&read(&t)), ["User", "Queue1", "App", "DB"]);

        // Texts.
        for (l, new) in [(4, "sign in"), (5, "fast"), (6, "ok"), (9, "bad"), (12, "one")] {
            let t = s.set_label(&by(l), new).unwrap().0;
            let r = read(&t);
            assert_eq!(r.label(r.item(l, "").unwrap()), new);
        }

        // Fragments and notes.
        let (t, _) = s.wrap("loop", by(7).at, by(8).at).unwrap();
        assert_eq!(lines(&read(&t))[7], "  loop condition");
        assert!(s.wrap("loop", by(4).at, by(7).at).is_err(), "crosses alt");
        assert!(s.wrap("opt", by(8).at, by(10).at).is_err(), "crosses else");
        let t = s.wrap("alt", by(4).at, bottom).unwrap().0;
        assert_eq!(read(&t).items.iter().filter(|i| i.kind == Kind::Else).count(), 2);
        let (t, at) = s.add_note(8, "").unwrap();
        assert_eq!(lines(&read(&t))[at], "  note right : note");
        read(&s.add_note(1, "User").unwrap().0);

        // Deleting.
        assert_eq!(read(&s.delete(&by(6)).unwrap()).items.len(), s.items.len() - 2);
        let r = read(&s.delete(db).unwrap());
        assert_eq!(keys(&r), ["User", "App"]);
        assert!(!r.text.contains("DB") && !r.text.contains("end note"), "{}", r.text);
        let t = s.delete(&by(4)).unwrap();
        assert!(!t.contains("slow"));
        read(&t);
    }

    #[test]
    fn untraceable_text_is_left_alone() {
        let svg = r#"<svg data-diagram-type="SEQUENCE"></svg>"#;
        assert!(Sequence::read("@startuml\nA -> B\n@enduml", svg).is_some());
        assert!(Sequence::read("@startuml\n!$x = 1\nA -> B\n@enduml", svg).is_none());
        assert!(Sequence::read("@startuml\nA -> B\n@enduml", "<svg/>").is_none());
    }

    /// Boxed participants stay put; new ones go after the box.
    #[test]
    fn boxes_are_kept() {
        let Some(jar) = installed_jar(&Default::default()) else { return };
        let text = "@startuml\n' comment\nbox \"In\"\nparticipant A\nparticipant \"B b\"\nend box\nA -> \"B b\" : x\n@enduml\n";
        let s = Sequence::read(text, &render_svg(&jar, text).unwrap()).unwrap();
        assert!(s.move_participant("B b", 0.0).is_err());
        assert_eq!(s.add_participant("actor", 0.0).unwrap().1, 6);
        let t = s.set_label(s.participant("B b").unwrap(), "Bee").unwrap().0;
        assert!(t.contains("participant \"Bee\"") && t.contains("A -> \"Bee\" : x"));
        assert_eq!(s.label(s.item(6, "").unwrap()), "x");
    }
}
