//! PlantUML text generation (positions round-trip as `' pos` comments).

use super::*;
use crate::model::{Dash, DiagramDoc, RelationKind, Shape, ShapeKind, Side, color_hex, parse_color};
use std::collections::HashMap;

pub(crate) fn gen_arrow(kind: RelationKind) -> &'static str {
    use RelationKind::*;
    match kind {
        Association | Link | FreeLine => "--",
        DirectedAssociation | Containment | Connector | DirectedLink => "-->",
        Aggregation => "o--",
        Composition => "*--",
        Generalization => "--|>",
        Dependency | TemplateBinding | RoleBinding => "..>",
        Realization => "..|>",
        NoteLink => "..",
    }
}

pub(crate) fn keyword_for_kind(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Actor => "actor",
        ShapeKind::Database => "database",
        ShapeKind::Package => "package",
        ShapeKind::Note => "note",
        ShapeKind::Component => "component",
        ShapeKind::Interface => "interface",
        ShapeKind::Box => "rectangle",
        ShapeKind::Usecase => "usecase",
        ShapeKind::Class => "class",
    }
}

/// Most faithful keyword: the original tool when it is a native PlantUML
/// keyword, otherwise derived from the visual kind.
pub fn keyword_for(shape: &Shape) -> String {
    let t = shape.tool.as_deref().map(str::to_lowercase);
    match t.as_deref() {
        Some("enumeration") => "enum".into(),
        Some("abstract class") | Some("abstract") => "abstract class".into(),
        Some(t) if NATIVE_KEYWORDS.contains(&t) => t.into(),
        _ => keyword_for_kind(shape.kind()).into(),
    }
}

pub(crate) fn puml_safe(s: &str) -> String {
    let s = Some(split_generic(s).0).filter(|n| !n.is_empty()).unwrap_or(s);
    let t: String = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if t.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
    {
        t
    } else {
        let mut h: i32 = 0;
        for c in s.encode_utf16() {
            h = h.wrapping_mul(31).wrapping_add(c as i32);
        }
        format!("e_{}", h.unsigned_abs())
    }
}

/// Font of the style editor as creole tags; they work per line.
fn font_tags(sh: &Shape) -> String {
    let Some(st) = &sh.style else {
        return String::new();
    };
    let size = st.font_size.map(|s| format!("<size:{}>", s.round()));
    let font = st.font.as_ref().map(|f| format!("<font:{f}>"));
    size.unwrap_or_default() + &font.unwrap_or_default()
}

/// ` #fill;line:..;text:..;line.dashed`, or nothing.
fn inline_style(sh: &Shape, kw: &str) -> String {
    let Some(st) = &sh.style else {
        return String::new();
    };
    let hex = |c: &Option<String>| {
        let c = parse_color(c.as_deref()?)?;
        Some(color_hex(c).trim_start_matches('#').to_string())
    };
    let mut parts: Vec<String> = hex(&st.fill).into_iter().collect();
    // PlantUML takes only a fill on these two.
    if kw != "object" && (kw != "note" || sh.note_of.is_some()) {
        parts.extend(hex(&st.stroke).map(|c| format!("line:{c}")));
        parts.extend(hex(&st.text).map(|c| format!("text:{c}")));
        match st.dash {
            Some(Dash::Dashed) => parts.push("line.dashed".into()),
            Some(Dash::Dotted) => parts.push("line.dotted".into()),
            _ => {}
        }
    }
    if parts.is_empty() {
        return String::new();
    }
    format!(" #{}", parts.join(";"))
}

pub(crate) fn decl(sh: &Shape, alias: &str) -> String {
    let kw = keyword_for(sh);
    let font = font_tags(sh);
    let flat: Vec<String> = sh
        .label
        .replace('"', "'")
        .split('\n')
        .map(|l| format!("{font}{l}"))
        .collect();
    let stereo = match (&sh.stereo, &sh.tool) {
        (Some(s), _) => format!(" <<{s}>>"),
        // `enum` already says Enumeration; other tool names are stereotypes.
        (_, Some(t)) if t.to_lowercase() != kw && t != "Enumeration" => format!(" <<{t}>>"),
        _ => String::new(),
    };
    format!(
        "{kw} \"{}\" as {alias}{stereo}{}",
        flat.join("\\n"),
        inline_style(sh, &kw)
    )
}

pub fn describe_shape(sh: &Shape) -> String {
    decl(sh, &puml_safe(sh.label.split('\n').next().unwrap_or("e")))
}

pub fn generate_plantuml(d: &DiagramDoc) -> String {
    generate_keyed(d).0
}

/// Text plus, per shape id, the key PlantUML's SVG knows it by: the alias,
/// or `line:N` for notes, which PlantUML names only by source line.
pub fn generate_keyed(d: &DiagramDoc) -> (String, HashMap<String, String>) {
    if let Some(src) = &d.source {
        return (src.clone(), HashMap::new());
    }
    let title = d
        .title
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(&d.name)
        .replace('\n', "\\n");
    let mut lines = vec!["@startuml".to_string(), format!("title {title}")];
    let mut keys: HashMap<String, String> = HashMap::new();
    if let Some(p) = &d.preamble {
        lines.extend(p.iter().cloned());
    }
    // PlantUML rejects class-family elements next to actors, usecases,
    // components... unless mixing is switched on.
    const CLASSY: &[&str] = &["class", "interface", "abstract class", "enum", "annotation"];
    let kws: Vec<String> = d
        .shapes
        .iter()
        .filter(|s| s.kind() != ShapeKind::Note)
        .map(keyword_for)
        .collect();
    let classy = kws.iter().any(|k| CLASSY.contains(&k.as_str()));
    let other = kws.iter().any(|k| !CLASSY.contains(&k.as_str()));
    let mixing_on = lines
        .iter()
        .any(|l| l.starts_with("allowmixing") || l.starts_with("allow_mixing"));
    // Only these: PlantUML would read a sequence diagram, not shapes.
    const LIFELINES: &[&str] = &[
        "actor", "boundary", "control", "entity", "database", "collections", "queue",
    ];
    let sequence = !kws.is_empty() && kws.iter().all(|k| LIFELINES.contains(&k.as_str()));
    if (classy && other || sequence) && !mixing_on {
        lines.push("allowmixing".into());
    }
    let ids: Vec<&str> = d.shapes.iter().map(|s| s.id.as_str()).collect();
    let mut alias_of: HashMap<&str, String> = HashMap::new();
    let mut used = std::collections::HashSet::new();
    for s in &d.shapes {
        let first = s
            .label
            .split('\n')
            .next()
            .filter(|l| !l.is_empty())
            .unwrap_or(&s.id);
        let own = s.alias.as_ref().filter(|a| puml_safe(a) == **a);
        let mut alias = own.cloned().unwrap_or_else(|| puml_safe(first));
        if used.contains(&alias) {
            let suffix: String = s.id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            alias = format!("{alias}_{suffix}");
        }
        used.insert(alias.clone());
        alias_of.insert(&s.id, alias);
    }
    fn parent<'a>(s: &'a Shape, ids: &[&str]) -> Option<&'a str> {
        s.parent_id.as_deref().filter(|p| ids.contains(p))
    }
    fn emit(
        pid: Option<&str>,
        d: &DiagramDoc,
        alias_of: &HashMap<&str, String>,
        ids: &[&str],
        lines: &mut Vec<String>,
        keys: &mut HashMap<String, String>,
    ) {
        for s in d.shapes.iter().filter(|s| parent(s, ids) == pid) {
            let alias = &alias_of[s.id.as_str()];
            if s.kind() == ShapeKind::Note
                && let Some(of) = s.note_of.as_deref().filter(|o| ids.contains(o))
            {
                let target = alias_of.get(of).cloned().unwrap_or(of.to_string());
                let side = s.note_side.unwrap_or(Side::Right).as_str();
                // PlantUML tags a note with its first body line (0-based).
                keys.insert(s.id.clone(), format!("line:{}", lines.len() + 1));
                lines.push(format!("note {side} of {target}{}", inline_style(s, "note")));
                let font = font_tags(s);
                for ln in s.label.split('\n') {
                    lines.push(if ln.is_empty() {
                        String::new()
                    } else {
                        format!("  {font}{ln}")
                    });
                }
                lines.push("end note".into());
                continue;
            }
            keys.insert(s.id.clone(), alias.clone());
            let has_kids = d
                .shapes
                .iter()
                .any(|k| parent(k, ids) == Some(s.id.as_str()));
            if has_kids {
                lines.push(format!("{} {{", decl(s, alias)));
                emit(Some(&s.id), d, alias_of, ids, lines, keys);
                lines.push("}".into());
            } else if !s.members.is_empty()
                && matches!(s.kind(), ShapeKind::Class | ShapeKind::Interface)
            {
                lines.push(format!("{} {{", decl(s, alias)));
                lines.extend(s.members.iter().map(|m| format!("  {m}")));
                lines.push("}".into());
            } else {
                lines.push(decl(s, alias));
            }
            let tool = s
                .tool
                .as_deref()
                .map(|t| format!(" tool={t}"))
                .unwrap_or_default();
            lines.push(format!(
                "' pos {alias}: {},{}{tool}",
                s.x.round(),
                s.y.round()
            ));
        }
    }
    emit(None, d, &alias_of, &ids, &mut lines, &mut keys);
    for r in &d.relations {
        let from = alias_of
            .get(r.from.as_str())
            .cloned()
            .unwrap_or(r.from.clone());
        let to = alias_of.get(r.to.as_str()).cloned().unwrap_or(r.to.clone());
        let suffix = r
            .label
            .as_deref()
            .map(|l| format!(" : {l}"))
            .unwrap_or_default();
        let fm = r
            .from_mult
            .as_deref()
            .map(|m| format!(" \"{m}\""))
            .unwrap_or_default();
        let tm = r
            .to_mult
            .as_deref()
            .map(|m| format!("\"{m}\" "))
            .unwrap_or_default();
        // PlantUML names a link by its source line (0-based).
        keys.insert(r.id.clone(), format!("link:{}", lines.len()));
        let own = r.arrow.as_deref().and_then(|a| {
            let (_, _, plain) = find_arrow(a)?;
            (arrow_kind(plain) == r.kind).then_some((a, arrow_reversed(plain)))
        });
        lines.push(match own {
            Some((arrow, true)) => {
                let (fm, tm) = (fm.trim_start(), tm.trim_end());
                let gap = |m: &str| if m.is_empty() { "" } else { " " };
                format!("{to}{}{tm} {arrow} {fm}{}{from}{suffix}", gap(tm), gap(fm))
            }
            Some((arrow, false)) => format!("{from}{fm} {arrow} {tm}{to}{suffix}"),
            None => format!("{from}{fm} {} {tm}{to}{suffix}", gen_arrow(r.kind)),
        });
    }
    if let Some(l) = &d.legend {
        lines.extend(l.iter().cloned());
    }
    lines.push("@enduml".into());
    (lines.join("\n") + "\n", keys)
}
