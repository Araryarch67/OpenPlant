//! Line-by-line parser: declarations, nesting, notes, relations.

use super::*;
use crate::model::{Relation, Shape, ShapeKind, ShapeStyle, Side, nid};
use std::collections::HashMap;

pub(crate) struct Parser {
    pub(crate) shapes: Vec<Shape>,
    pub(crate) relations: Vec<Relation>,
    pub(crate) index: HashMap<String, String>,
    pub(crate) col: usize,
    pub(crate) pkg_stack: Vec<String>,
    pub(crate) parent_of: HashMap<String, String>,
    pub(crate) children_of: HashMap<String, Vec<String>>,
    pub(crate) note_targets: Vec<(String, Side, String)>,
    pub(crate) skipped: Vec<String>,
}

impl Parser {
    fn ensure(
        &mut self,
        display: &str,
        kind: ShapeKind,
        alias: Option<&str>,
        tool: &str,
    ) -> String {
        let key = alias.unwrap_or(display).to_string();
        if let Some(id) = self.index.get(&key) {
            return id.clone();
        }
        let id = nid("p");
        self.index.insert(key, id.clone());
        let mut style: Option<ShapeStyle> = None;
        let label = display
            .replace("\\n", "\n")
            .split('\n')
            .map(|l| {
                let c = FONT_TAGS.captures(l).expect("every part is optional");
                if let Some(s) = c.get(1).and_then(|m| m.as_str().parse().ok()) {
                    style.get_or_insert_default().font_size = Some(s);
                }
                if let Some(f) = c.get(2) {
                    style.get_or_insert_default().font = Some(f.as_str().into());
                }
                l[c[0].len()..].to_string()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let lines = label.split('\n').count() as f32;
        let w = 170.0;
        let h = match kind {
            ShapeKind::Actor => 140.0,
            ShapeKind::Note => (44.0 + lines * 16.0).max(96.0),
            _ => 96.0,
        };
        let x = 80.0 + (self.col % 4) as f32 * 240.0;
        let y = 80.0 + (self.col / 4) as f32 * 200.0;
        self.col += 1;
        self.shapes.push(Shape {
            id: id.clone(),
            label,
            x,
            y,
            w,
            h,
            kind: Some(kind),
            tool: Some(tool.to_string()),
            parent_id: None,
            note_side: None,
            note_of: None,
            style,
            members: vec![],
            alias: alias
                .filter(|a| !a.starts_with("__note"))
                .map(str::to_string),
            stereo: None,
        });
        id
    }

    fn set_style(&mut self, id: &str, st: ShapeStyle) {
        if let Some(s) = self.shapes.iter_mut().find(|s| s.id == id) {
            let old = s.style.take().unwrap_or_default();
            s.style = Some(ShapeStyle {
                font: old.font,
                font_size: old.font_size,
                ..st
            });
        }
    }

    fn track_parent(&mut self, id: &str) {
        if let Some(top) = self.pkg_stack.last().cloned()
            && !self.parent_of.contains_key(id)
        {
            self.parent_of.insert(id.to_string(), top.clone());
            self.children_of
                .entry(top)
                .or_default()
                .push(id.to_string());
        }
    }
}

/// Lines of a `{ ... }` class body up to its closing `}`.
fn take_body(lines: &[&str], idx: &mut usize) -> Vec<String> {
    let mut out = vec![];
    while *idx < lines.len() {
        let l = lines[*idx].trim();
        *idx += 1;
        if l == "}" {
            break;
        }
        if !l.is_empty() {
            out.push(l.to_string());
        }
    }
    out
}

impl Parser {
    fn add_members(&mut self, id: &str, members: Vec<String>) {
        if let Some(s) = self.shapes.iter_mut().find(|s| s.id == id) {
            s.members.extend(members);
        }
    }
}

pub fn parse_plantuml(text: &str) -> ParsedDiagram {
    let mut p = Parser {
        shapes: vec![],
        relations: vec![],
        index: HashMap::new(),
        col: 0,
        pkg_stack: vec![],
        parent_of: HashMap::new(),
        children_of: HashMap::new(),
        note_targets: vec![],
        skipped: vec![],
    };
    let mut title: Option<String> = None;
    let mut title_text: Option<String> = None;
    let mut pos_map: HashMap<String, (f32, f32, Option<String>)> = HashMap::new();
    let mut preamble: Vec<String> = vec![];
    let mut legend: Vec<String> = vec![];
    let mut pkg_blocks_seen = false;
    let mut started = false;

    let lines: Vec<&str> = text.split('\n').collect();
    // (closing line, keep into preamble?)
    let mut skip: Option<(&str, bool)> = None;
    let mut idx = 0;
    while idx < lines.len() {
        let raw = lines[idx];
        let line = raw.trim();
        idx += 1;
        if line.is_empty() {
            continue;
        }
        if let Some((close, to_preamble)) = skip {
            let done = line == close || line == "endlegend" || line == "end legend";
            let keep = if done {
                line.to_string()
            } else {
                raw.trim_end().to_string()
            };
            if to_preamble {
                preamble.push(keep)
            } else {
                legend.push(keep)
            }
            if done {
                skip = None;
            }
            continue;
        }
        if SKIN_BLOCK.is_match(line) {
            skip = Some(("}", true));
            preamble.push(line.to_string());
            continue;
        }
        if LEGEND_START.is_match(line) {
            skip = Some(("endlegend", false));
            legend.push(line.to_string());
            continue;
        }
        if line.starts_with('\'') {
            if let Some(c) = POS_COMMENT.captures(line) {
                pos_map.insert(
                    c[1].to_string(),
                    (
                        c[2].parse().unwrap_or(0.0),
                        c[3].parse().unwrap_or(0.0),
                        c.get(4)
                            .map(|m| m.as_str().trim().to_string())
                            .filter(|s| !s.is_empty()),
                    ),
                );
            } else {
                preamble.push(line.to_string());
            }
            continue;
        }
        if line == "@enduml" {
            continue;
        }
        if line == "}" {
            p.pkg_stack.pop();
            continue;
        }
        if let Some(rest) = line.strip_prefix("@startuml") {
            let rest = rest.trim();
            if std::mem::replace(&mut started, true) {
                p.skipped.push(line.to_string()); // a second diagram in the file
            }
            if !rest.is_empty() && title.is_none() {
                title = Some(rest.replace('_', " "));
            }
            continue;
        }
        if let Some(c) = TITLE.captures(line) {
            // Explicit title wins over the @startuml name (last wins, like PlantUML).
            title = Some(c[1].replace("\\n", " ").trim().to_string());
            title_text = Some(c[1].replace("\\n", "\n").trim().to_string());
            continue;
        }
        if PREAMBLE.is_match(line) {
            preamble.push(line.to_string());
            continue;
        }

        if let Some(c) = NOTE_START.captures(line) {
            let label = if let Some(one) = c.get(4) {
                one.as_str().trim().to_string()
            } else {
                let mut body = vec![];
                while idx < lines.len() && !matches!(lines[idx].trim(), "end note" | "endnote") {
                    body.push(lines[idx].trim().to_string());
                    idx += 1;
                }
                idx += 1;
                body.join("\n")
            };
            let style = c.get(3).map(|m| parse_style(&m.as_str()[1..]));
            if label.is_empty() || style == Some(None) {
                p.skipped.push(line.to_string());
            } else {
                let key = format!("__note{}", p.shapes.len());
                let id = p.ensure(&label, ShapeKind::Note, Some(&key), "Note");
                let side = match &c[1] {
                    "left" => Side::Left,
                    "top" => Side::Top,
                    "bottom" => Side::Bottom,
                    _ => Side::Right,
                };
                if let Some(Some(st)) = style {
                    p.set_style(&id, st);
                }
                p.note_targets.push((id.clone(), side, c[2].to_string()));
                p.track_parent(&id);
            }
            continue;
        }

        if let Some(c) = IFACE_SHORT.captures(line) {
            if let Some((name, alias)) = parse_decl_rest(&c[1]) {
                let key = alias.clone().unwrap_or(name.clone());
                if !p.index.contains_key(&key) {
                    let id = p.ensure(&name, ShapeKind::Interface, alias.as_deref(), "Interface");
                    p.track_parent(&id);
                }
            } else {
                p.skipped.push(line.to_string());
            }
            continue;
        }

        if let Some(c) = SHORT_DECL.captures(line)
            && !c[1].contains(',')
        {
            let wrap = &c[1];
            let inner = wrap[1..wrap.len() - 1].trim().to_string();
            let (kind, tool) = match wrap.as_bytes()[0] {
                b'(' => (ShapeKind::Usecase, "Usecase"),
                b':' => (ShapeKind::Actor, "Actor"),
                _ => (ShapeKind::Component, "Component"),
            };
            let alias = strip_alias(c.get(2));
            let key = alias.clone().unwrap_or(inner.clone());
            if !inner.is_empty() && !p.index.contains_key(&key) {
                let id = p.ensure(&inner, kind, alias.as_deref(), tool);
                p.track_parent(&id);
            }
            continue;
        }

        let decl = match (ABSTRACT.captures(line), DECL_RE.captures(line)) {
            (Some(c), _) => Some((ShapeKind::Class, "Abstract Class", c[1].to_string())),
            (_, Some(c)) => {
                let (kind, tool) = keyword(&c[1]).expect("DECL_RE keywords are mapped");
                Some((kind, tool, c[2].to_string()))
            }
            _ => None,
        };
        if let Some((kind, tool, rest)) = decl {
            let stereo = STEREO.captures(&rest).map(|s| s[1].trim().to_string());
            // One stereotype fits a shape; a second one stays in the text.
            let mut rest = STEREO.replace(&rest, "").trim().to_string();
            let opens_brace = rest.ends_with('{');
            let bare = rest.trim_end_matches('{').trim_end().to_string();
            let style = INLINE_STYLE.captures(&bare).map(|c| {
                rest = c[1].to_string();
                parse_style(&c[2])
            });
            let has_body = matches!(kind, ShapeKind::Class | ShapeKind::Interface);
            let nestable = matches!(
                kind,
                ShapeKind::Package | ShapeKind::Box | ShapeKind::Component | ShapeKind::Database
            );
            let fits = style != Some(None) && (!opens_brace || has_body || nestable);
            if let Some((name, alias)) = parse_decl_rest(&rest).filter(|_| fits) {
                let key = alias.clone().unwrap_or(name.clone());
                let is_new = !p.index.contains_key(&key);
                let id = p.ensure(&name, kind, alias.as_deref(), tool);
                if let Some(s) = p.shapes.iter_mut().find(|s| s.id == id) {
                    s.stereo = stereo.or(s.stereo.take());
                }
                if let Some(Some(st)) = style {
                    p.set_style(&id, st);
                }
                if opens_brace && has_body {
                    let body = take_body(&lines, &mut idx);
                    p.add_members(&id, body);
                }
                if is_new {
                    p.track_parent(&id);
                }
                if opens_brace && nestable {
                    pkg_blocks_seen = true;
                    p.children_of.entry(id.clone()).or_default();
                    p.pkg_stack.push(id);
                }
            } else {
                p.skipped.push(line.to_string());
            }
            continue;
        }

        let mut matched = false;
        // `A::field --> B` points at a member; the canvas has no such ends.
        let arrows = if line.contains("::") { &[] } else { REL_ARROWS };
        for arrow in arrows {
            let Some(at) = line.find(arrow) else { continue };
            if at == 0 {
                continue;
            }
            let mut raw_left = &line[..at];
            let mut from_mult = None;
            if let Some(c) = MULT_LEFT.captures(raw_left) {
                from_mult = Some(c[2].to_string());
                raw_left = c.get(1).unwrap().as_str();
            }
            let left = strip_wrapper(&strip_quotes(raw_left));
            let mut right_part = line[at + arrow.len()..].trim().to_string();
            let mut label = None;
            if let Some(colon) = right_part.find(':') {
                let l = right_part[colon + 1..].trim().to_string();
                label = (!l.is_empty()).then_some(l);
                right_part = right_part[..colon].trim().to_string();
            }
            let mut to_mult = None;
            if let Some(c) = MULT_RIGHT.captures(&right_part.clone()) {
                to_mult = Some(c[1].to_string());
                right_part = c[2].to_string();
            }
            let raw_right = right_part.clone();
            let right = strip_wrapper(&strip_quotes(&raw_right));
            if left.is_empty() || right.is_empty() {
                continue;
            }
            // Plain tokens must be simple names; quoted/wrapped ones may hold spaces.
            if raw_left.trim() == left && !BARE.is_match(&left) {
                continue;
            }
            if raw_right.trim() == right && !BARE.is_match(&right) {
                continue;
            }
            let (gf, tf) = guess(raw_left);
            let (gt, tt) = guess(&raw_right);
            let from = match p.index.get(&left) {
                Some(id) => id.clone(),
                None => {
                    let id = p.ensure(&left, gf, None, tf);
                    p.track_parent(&id);
                    id
                }
            };
            let to = match p.index.get(&right) {
                Some(id) => id.clone(),
                None => {
                    let id = p.ensure(&right, gt, None, tt);
                    p.track_parent(&id);
                    id
                }
            };
            // `B --o A` is `A o-- B`: the whole (diamond) comes first.
            let (ff, tt, from_mult, to_mult) = if arrow.starts_with('<')
                || arrow.ends_with(['o', '*'])
            {
                (to, from, to_mult, from_mult)
            } else {
                (from, to, from_mult, to_mult)
            };
            p.relations.push(Relation {
                id: nid("r"),
                from: ff,
                to: tt,
                kind: arrow_kind(arrow),
                tool: None,
                label,
                from_mult,
                to_mult,
            });
            matched = true;
            break;
        }
        // `Name : member` adds one member to a declared class.
        if !matched
            && let Some(c) = MEMBER_LINE.captures(line)
            && let Some(id) = p.index.get(&c[1]).cloned()
        {
            p.add_members(&id, vec![c[2].trim().to_string()]);
            matched = true;
        }
        if !matched {
            p.skipped.push(line.to_string());
        }
    }

    if pkg_blocks_seen {
        layout_grouped(&mut p);
    }
    let rev: HashMap<String, String> = p
        .index
        .iter()
        .map(|(k, v)| (v.clone(), k.clone()))
        .collect();
    for sh in &mut p.shapes {
        sh.fit_members();
        if let Some(pid) = p.parent_of.get(&sh.id) {
            sh.parent_id = Some(pid.clone());
        }
        let saved = rev
            .get(&sh.id)
            .and_then(|k| pos_map.get(k))
            .or_else(|| pos_map.get(&sh.label));
        if let Some((x, y, tool)) = saved {
            sh.x = x.round();
            sh.y = y.round();
            // Toolbox elements PlantUML has no keyword for are written as
            // stereotypes; the comment tells them from real ones.
            if tool.is_some() && *tool == sh.stereo {
                sh.tool = sh.stereo.take();
            }
        }
    }
    ParsedDiagram {
        shapes: p.shapes,
        relations: p.relations,
        title,
        title_text,
        preamble,
        legend,
        skipped: p.skipped,
    }
}
