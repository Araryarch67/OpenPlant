//! Real PlantUML through a local `plantuml.jar` (Java): the only renderer.
//! Previews and exports come from it, and its layout is copied onto the canvas.

use crate::model::{DiagramDoc, DrawnLink, Relation, parse_color};
use crate::services::settings::{Settings, config_dir};
use regex::Regex;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock};

pub const JAR_VERSION: &str = "1.2026.10";

pub fn jar_url() -> String {
    format!(
        "https://github.com/plantuml/plantuml/releases/download/v{JAR_VERSION}/plantuml-{JAR_VERSION}.jar"
    )
}

/// Configured jar: settings, then `PLANTUML_JAR`, then the config folder.
pub fn jar_path(s: &Settings) -> Option<PathBuf> {
    if !s.plantuml_jar.trim().is_empty() {
        return Some(PathBuf::from(s.plantuml_jar.trim()));
    }
    std::env::var_os("PLANTUML_JAR")
        .map(PathBuf::from)
        .or_else(|| config_dir().map(|d| d.join("plantuml.jar")))
}

/// The jar, only if it is actually there.
pub fn installed_jar(s: &Settings) -> Option<PathBuf> {
    jar_path(s).filter(|p| p.is_file())
}

fn command(program: &str) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut c = Command::new(program);
    // No console window flashing up from the GUI on Windows.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

pub fn java_ok() -> bool {
    command("java")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Downloads the official jar (written to `<dest>.part`, then renamed, so a
/// broken download never looks installed).
pub fn install_jar(dest: &Path) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let res = ureq::get(&jar_url()).call().map_err(|e| e.to_string())?;
    let part = dest.with_extension("jar.part");
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let n = std::io::copy(&mut res.into_body().into_reader(), &mut f).map_err(|e| e.to_string())?;
    drop(f);
    // The release jar is ~28 MB; anything tiny is an error page.
    if n < 1_000_000 {
        let _ = std::fs::remove_file(&part);
        return Err(format!("download too small ({n} bytes)"));
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

/// `java -jar plantuml.jar -tsvg -pipe`. Syntax errors come back as `Err`
/// with PlantUML's own message (`line N: ...`).
pub fn render_svg(jar: &Path, text: &str) -> Result<String, String> {
    String::from_utf8(render(jar, text, "-tsvg")?).map_err(|e| e.to_string())
}

static DIAGRAM_TYPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"data-diagram-type="(\w+)""#).unwrap());

/// PlantUML's own verdict on what `text` is: CLASS, DESCRIPTION (use case,
/// component, deployment), SEQUENCE, ACTIVITY, STATE, ... `None` when it
/// does not render.
pub fn diagram_type(jar: &Path, text: &str) -> Option<String> {
    check(text, Some(jar)).1
}

fn render(jar: &Path, text: &str, format: &str) -> Result<Vec<u8>, String> {
    let mut child = command("java")
        .args(["-Djava.awt.headless=true", "-jar"])
        .arg(jar)
        .args([format, "-pipe", "-charset", "UTF-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Java not found ({e}). Install Java 11+ first."))?;
    child
        .stdin
        .take()
        .ok_or("no stdin")?
        .write_all(text.as_bytes())
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    // stderr: "ERROR\n<0-based line>\n<message>\n..."
    let err = String::from_utf8_lossy(&out.stderr);
    let mut l = err.lines().map(str::trim).filter(|l| !l.is_empty());
    Err(match (l.next(), l.next(), l.next()) {
        (Some("ERROR"), Some(n), Some(msg)) => match n.parse::<usize>() {
            Ok(n) => format!("line {}: {msg}", n + 1),
            Err(_) => format!("{n}: {msg}"),
        },
        _ => format!("PlantUML failed: {}", err.trim()),
    })
}

/// Problems that keep `text` from rendering. PlantUML itself is the judge;
/// without a jar only the envelope is checked. Empty = good.
pub fn validate(text: &str, jar: Option<&Path>) -> Vec<String> {
    check(text, jar).0
}

/// `validate` and `diagram_type` from a single PlantUML run.
pub fn check(text: &str, jar: Option<&Path>) -> (Vec<String>, Option<String>) {
    let (mut issues, mut kind) = (vec![], None);
    if !text.contains("@startuml") || !text.contains("@enduml") {
        issues.push("Missing @startuml / @enduml.".to_string());
    }
    match jar.map(|j| render_svg(j, text)) {
        Some(Ok(svg)) => kind = DIAGRAM_TYPE.captures(&svg).map(|c| c[1].to_string()),
        Some(Err(e)) => issues.push(format!("PlantUML: {e}")),
        None => {}
    }
    (issues, kind)
}

/// System fonts, read once. PlantUML asks for "sans-serif"; where Arial is
/// missing (most Linux systems) the closest installed one stands in.
static FONTS: LazyLock<Arc<resvg::usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = resvg::usvg::fontdb::Database::new();
    db.load_system_fonts();
    let has = |f: &str| db.faces().any(|face| face.families.iter().any(|(n, _)| n == f));
    let sans = ["Arial", "Helvetica", "Liberation Sans", "DejaVu Sans", "Noto Sans"];
    if let Some(f) = sans.into_iter().find(|f| has(f)) {
        db.set_sans_serif_family(f);
    }
    Arc::new(db)
});

/// Rasterises PlantUML's SVG (preview thumbnails, MCP images).
pub fn svg_to_png(svg: &str, scale: f32) -> Result<Vec<u8>, String> {
    let opt = resvg::usvg::Options {
        fontdb: FONTS.clone(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    // Huge diagrams: shrink the scale to stay under ~100 MP.
    let area = tree.size().width() * tree.size().height();
    let scale = scale.min((100e6 / area.max(1.0)).sqrt());
    let size = tree
        .size()
        .to_int_size()
        .scale_by(scale)
        .ok_or("diagram too large")?;
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("diagram too large")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().map_err(|e| e.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

static GROUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<g class="(?:entity|cluster)"([^>]*)>"#).unwrap());
static G_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<g\b[^>]*>|</g>").unwrap());
static ELEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(rect|ellipse|path|polygon|text|line)\b([^>]*)>").unwrap());
static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([\w-]+)="([^"]*)""#).unwrap());
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z]|-?\d+(?:\.\d+)?").unwrap());

/// End points of an absolute SVG path (or polygon list). Arcs carry radius
/// and flags before their end point, so only their last pair counts.
fn path_points(d: &str) -> Vec<(f32, f32)> {
    let (mut out, mut nums, mut cmd) = (vec![], Vec::<f32>::new(), 'M');
    let mut flush = |cmd: char, nums: &mut Vec<f32>| {
        let step = if cmd.eq_ignore_ascii_case(&'a') { 7 } else { 2 };
        for g in nums.chunks_exact(step) {
            out.push((g[step - 2], g[step - 1]));
        }
        nums.clear();
    };
    for t in TOKEN.find_iter(d).map(|m| m.as_str()) {
        match t.parse::<f32>() {
            Ok(v) => nums.push(v),
            Err(_) => {
                flush(cmd, &mut nums);
                cmd = t.chars().next().unwrap_or('M');
            }
        }
    }
    flush(cmd, &mut nums);
    out
}

/// Bounding box of every entity/cluster in PlantUML's SVG, keyed
/// by alias (last segment of the qualified name) or `line:N` for notes.
pub fn parse_layout(svg: &str) -> HashMap<String, Placed> {
    groups(svg).into_iter().map(|(k, p, _)| (k, p)).collect()
}

static DEFS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<defs>.*?</defs>").unwrap());

static FONT_GROUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<g font-family="[^>]*>"#).unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<g class="link"([^>]*)>(.*?)</g>"#).unwrap()
});
static LINK_PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(path|polygon|text)\b([^>]*)>([^<]*)").unwrap());

/// A line in PlantUML's SVG, not yet matched to a relation.
struct SvgLink {
    /// `link:N`, by source line. Only Graphviz layouts have it, not the
    /// built-in one PlantUML falls back to without Graphviz.
    key: Option<String>,
    /// SVG ids of the two ends.
    ends: [String; 2],
    /// Order in the source.
    nth: u32,
    link: DrawnLink,
}

/// Every line of PlantUML's SVG, in source order.
fn links(svg: &str) -> Vec<SvgLink> {
    let mut out = vec![];
    for g in LINK.captures_iter(svg) {
        let mut link = DrawnLink::default();
        for e in LINK_PART.captures_iter(&g[2]) {
            let a: HashMap<&str, &str> = ATTR
                .captures_iter(e.get(2).unwrap().as_str())
                .map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
                .collect();
            let num = |k: &str| a.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let style = |k: &str| {
                let all = a.get("style").copied().unwrap_or("");
                all.split(';').find_map(|p| p.strip_prefix(k)?.strip_prefix(':'))
            };
            match &e[1] {
                // Curves only: "M p0 C c c p1 C ...".
                "path" if link.path.is_empty() => {
                    let d = a.get("d").copied().unwrap_or("");
                    if d.chars().any(|c| c.is_alphabetic() && c != 'M' && c != 'C') {
                        break;
                    }
                    link.path = path_points(d);
                    link.color = style("stroke").and_then(parse_color).unwrap_or(0x181818);
                    link.width = style("stroke-width").and_then(|w| w.parse().ok()).unwrap_or(1.0);
                    link.dash = style("stroke-dasharray").and_then(|d| {
                        let mut n = d.split(',').filter_map(|v| v.trim().parse().ok());
                        let on = n.next()?;
                        Some((on, n.next().unwrap_or(on)))
                    });
                }
                "polygon" => {
                    let points = path_points(a.get("points").copied().unwrap_or(""));
                    link.heads.push((points, a.get("fill").and_then(|f| parse_color(f))));
                }
                "text" => {
                    let text = e[3]
                        .replace("&lt;", "<")
                        .replace("&gt;", ">")
                        .replace("&quot;", "\"")
                        .replace("&#160;", " ")
                        .replace("&amp;", "&");
                    link.texts.push(((num("x"), num("y")), num("font-size"), text));
                }
                _ => {}
            }
        }
        if link.path.len() >= 4 {
            let head: HashMap<&str, &str> = ATTR
                .captures_iter(g.get(1).unwrap().as_str())
                .map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
                .collect();
            let get = |k: &str| head.get(k).copied().unwrap_or("");
            out.push(SvgLink {
                key: head.get("data-source-line").map(|n| format!("link:{n}")),
                ends: [get("data-entity-1").into(), get("data-entity-2").into()],
                nth: get("id").trim_start_matches("lnk").parse().unwrap_or(0),
                link,
            });
        }
    }
    out.sort_by_key(|l| l.nth);
    out
}

/// `links` with their ends: PlantUML may draw a curve from either end.
pub fn drawn_links(
    svg: &str,
    relations: &[Relation],
    keys: &HashMap<String, String>,
) -> Vec<(String, DrawnLink)> {
    let (placed, mut links) = (parse_layout(svg), links(svg));
    let uids: HashMap<String, String> = groups(svg)
        .into_iter()
        .filter_map(|(key, _, g)| {
            let head = &g[..g.find('>')?];
            let id = ATTR.captures_iter(head).find(|c| &c[1] == "id")?;
            Some((key, id[2].to_string()))
        })
        .collect();
    // Several lines between the same two shapes pair up in source order.
    let line = |r: &&Relation| {
        let key = keys.get(&r.id).and_then(|k| k.strip_prefix("link:"));
        key.and_then(|n| n.parse::<usize>().ok())
    };
    let mut relations: Vec<&Relation> = relations.iter().collect();
    relations.sort_by_key(line);
    let at = |id: &String| {
        let p = placed.get(keys.get(id)?)?;
        Some([p.x, p.y, p.w, p.h])
    };
    let gap = |(x, y): (f32, f32), r: &[f32; 4]| {
        let dx = (r[0] - x).max(x - r[0] - r[2]).max(0.0);
        dx.hypot((r[1] - y).max(y - r[1] - r[3]).max(0.0))
    };
    relations
        .into_iter()
        .filter_map(|r| {
            let key = keys.get(&r.id)?;
            let uid = |id: &String| uids.get(keys.get(id)?);
            let ends = (uid(&r.from), uid(&r.to));
            let i = links.iter().position(|l| match &l.key {
                Some(k) => k == key,
                None => {
                    let [a, b] = [Some(&l.ends[0]), Some(&l.ends[1])];
                    ends == (a, b) || ends == (b, a)
                }
            })?;
            let mut link = links.remove(i).link;
            let (a, b) = (at(&r.from)?, at(&r.to)?);
            let (first, last) = (link.path[0], *link.path.last()?);
            if gap(first, &a) + gap(last, &b) > gap(first, &b) + gap(last, &a) {
                link.path.reverse();
            }
            link.ends = [(r.from.clone(), a), (r.to.clone(), b)];
            Some((r.id.clone(), link))
        })
        .collect()
}

/// Transparent margin around each sprite so edge strokes aren't clipped.
pub const SPRITE_PAD: f32 = 2.0;

/// Each entity/cluster of PlantUML's SVG cut out as its own standalone SVG
/// (viewBox = its box + `SPRITE_PAD`): the canvas paints these at the
/// shapes' positions, so elements look exactly like PlantUML yet stay
/// draggable.
pub fn sprites(svg: &str) -> Vec<(String, Placed, String)> {
    let defs = DEFS.find(svg).map_or("", |m| m.as_str());
    // The font is set once, on the group around everything.
    let font = FONT_GROUP.find(svg).map_or("<g>", |m| m.as_str());
    groups(svg)
        .into_iter()
        .map(|(key, p, g)| {
            let d = SPRITE_PAD;
            let frag = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">{defs}{font}{g}</g></svg>"#,
                x = p.x - d,
                y = p.y - d,
                w = p.w + 2.0 * d,
                h = p.h + 2.0 * d,
            );
            (key, p, frag)
        })
        .collect()
}

/// Length of the `<g>...</g>` element `s` starts with. Members with a
/// visibility sit in groups of their own inside it.
fn group_len(s: &str) -> Option<usize> {
    let mut depth = 0;
    for m in G_TAG.find_iter(s) {
        depth += if m.as_str() == "</g>" { -1 } else { 1 };
        if depth == 0 {
            return Some(m.end());
        }
    }
    None
}

/// (key, box, the group's own SVG) per entity/cluster.
fn groups(svg: &str) -> Vec<(String, Placed, String)> {
    let mut out = vec![];
    for g in GROUP.captures_iter(svg) {
        let from = g.get(0).unwrap().start();
        let Some(len) = group_len(&svg[from..]) else {
            continue;
        };
        let group = &svg[from..from + len];
        let head: HashMap<&str, &str> = ATTR
            .captures_iter(g.get(1).unwrap().as_str())
            .map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
            .collect();
        let Some(name) = head.get("data-qualified-name").copied() else {
            continue;
        };
        let key = match (name.strip_prefix("GMN"), head.get("data-source-line")) {
            (Some(n), Some(line)) if n.chars().all(|c| c.is_ascii_digit()) => {
                format!("line:{line}")
            }
            _ => name.rsplit('.').next().unwrap_or(name).to_string(),
        };
        if let Some([x, y, w, h]) = group_box(group) {
            out.push((key, Placed { x, y, w, h }, group.to_string()));
        }
    }
    out
}

/// x, y, w, h around everything drawn in a piece of SVG.
pub fn group_box(group: &str) -> Option<[f32; 4]> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut grow = |x: f32, y: f32| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for e in ELEM.captures_iter(group) {
        let a: HashMap<&str, &str> = ATTR
            .captures_iter(e.get(2).unwrap().as_str())
            .map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
            .collect();
        let f = |k: &str| a.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        match &e[1] {
            "rect" => {
                grow(f("x"), f("y"));
                grow(f("x") + f("width"), f("y") + f("height"));
            }
            "line" => {
                grow(f("x1"), f("y1"));
                grow(f("x2"), f("y2"));
            }
            "ellipse" => {
                grow(f("cx") - f("rx"), f("cy") - f("ry"));
                grow(f("cx") + f("rx"), f("cy") + f("ry"));
            }
            "text" => {
                grow(f("x"), f("y") - 14.0);
                grow(f("x") + f("textLength"), f("y") + 4.0);
            }
            kind => {
                let pts = a.get(if kind == "path" { "d" } else { "points" });
                for (x, y) in pts.map(|d| path_points(d)).unwrap_or_default() {
                    grow(x, y);
                }
            }
        }
    }
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

/// Moves shapes to PlantUML's layout. `keys` maps shape
/// id -> SVG key (from `generate_keyed`). Returns how many shapes moved.
pub fn apply_layout(
    doc: &mut DiagramDoc,
    keys: &HashMap<String, String>,
    placed: &HashMap<String, Placed>,
) -> usize {
    let mut n = 0;
    for sh in &mut doc.shapes {
        let Some(p) = keys.get(&sh.id).and_then(|k| placed.get(k)) else {
            continue;
        };
        sh.x = p.x.round();
        sh.y = p.y.round();
        sh.w = p.w.round().max(20.0);
        sh.h = p.h.round().max(20.0);
        // Our member rows are a bit taller than PlantUML's; never clip them.
        sh.fit_members();
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::RelationKind;
    use crate::plantuml::parse_plantuml;

    // Trimmed from real PlantUML 1.2026.10 output.
    const SVG: &str = r##"<svg><g class="cluster" data-qualified-name="Core_Domain" id="ent0001" data-source-line="1"><rect x="7" y="7" width="168" height="133" fill="#F1F1F1" style="stroke:#181818;stroke-width:1;" rx="2.5" ry="2.5"/><text x="47" y="23" fill="#000000" font-size="14" textLength="88">Core Domain</text></g><g class="entity" data-qualified-name="Core_Domain.US" id="ent0002" data-source-line="2"><rect x="31" y="40" width="120" height="36" fill="#DBEAFE" style="stroke:#2563EB;stroke-width:0.5;"/><text x="41" y="62" fill="#0F172A" font-size="14" textLength="100">User Service</text></g><g class="entity" data-qualified-name="GMN3" id="ent0004" data-source-line="5"><path d="M200,40 L260,40 L270,50 L270,80 L200,80 L200,40" fill="#FEFFDD" style="stroke:#181818;stroke-width:0.5;"/></g><g class="entity" data-qualified-name="B" id="ent0006" data-source-line="7"><ellipse cx="85.9" cy="200" rx="8" ry="8" fill="#FEF3C7" style="stroke:#D97706;stroke-width:0.5;"/><path d="M85.9,208 L85.9,235 M72.9,216 L98.9,216" fill="none"/></g></svg>"##;

    #[test]
    fn sprites_are_standalone_svgs() {
        let s = sprites(SVG);
        let (_, p, frag) = s.iter().find(|(k, _, _)| k == "US").unwrap();
        assert_eq!(p.w, 120.0);
        assert!(frag.contains(r#"viewBox="29 38 124 40""#), "{frag}");
        let png = svg_to_png(frag, 2.0).unwrap();
        assert_eq!(&png[..4], b"\x89PNG");
    }

    #[test]
    fn members_with_visibility_stay_in_the_sprite() {
        let svg = r##"<svg><g class="entity" data-qualified-name="A" id="e1"><rect x="0" y="0" width="50" height="60" fill="#F1F1F1"/><g data-visibility-modifier="PUBLIC_FIELD"><ellipse cx="8" cy="40" rx="3" ry="3" fill="none"/></g><text x="14" y="44" textLength="30">id</text></g></svg>"##;
        let (_, p, frag) = sprites(svg).remove(0);
        assert_eq!((p.w, p.h), (50.0, 60.0));
        assert!(frag.contains(">id</text></g></g></svg>"), "{frag}");
        assert!(svg_to_png(&frag, 1.0).is_ok());
    }

    #[test]
    fn arcs_do_not_stretch_boxes() {
        let pts = path_points("M1654,1733 L1654,1867 A6,6 0 0 0 1660,1873 L1926,1873");
        assert_eq!(
            pts,
            vec![
                (1654.0, 1733.0),
                (1654.0, 1867.0),
                (1660.0, 1873.0),
                (1926.0, 1873.0)
            ]
        );
    }

    #[test]
    fn reads_boxes_and_note_lines() {
        let p = parse_layout(SVG);
        assert_eq!(p.len(), 4);
        let us = &p["US"];
        assert_eq!((us.x, us.y, us.w, us.h), (31.0, 40.0, 120.0, 36.0));
        assert_eq!(p["Core_Domain"].w, 168.0);
        assert_eq!((p["line:5"].x, p["line:5"].w), (200.0, 70.0));
        let b = &p["B"];
        assert_eq!((b.y, b.h), (192.0, 43.0));
    }

    /// The sample, re-generated from the canvas, still renders in PlantUML
    /// and its layout reaches every shape. Needs a jar (else parser-only).
    #[test]
    fn generated_sample_is_valid_and_laid_out() {
        let p = parse_plantuml(include_str!(
            "../../sample-puml/enterprise-library-management.puml"
        ));
        assert!(p.skipped.is_empty(), "{:?}", p.skipped);
        let mut doc = DiagramDoc {
            id: "d".into(),
            name: p.title.clone().unwrap(),
            kind: "Class".into(),
            shapes: p.shapes,
            relations: p.relations,
            preamble: Some(p.preamble),
            legend: Some(p.legend),
            title: p.title_text,
            source: None,
        };
        let (text, keys) = crate::plantuml::generate_keyed(&doc);
        let jar = installed_jar(&Settings::default());
        assert!(validate(&text, jar.as_deref()).is_empty());
        if let Some(jar) = jar {
            // With Graphviz (where installed) and with PlantUML's own layout.
            for engine in ["", "!pragma layout smetana\n"] {
                let text = text.replace("@enduml", &format!("{engine}@enduml"));
                let placed = parse_layout(&render_svg(&jar, &text).unwrap());
                let missing: Vec<_> = doc
                    .shapes
                    .iter()
                    .filter(|s| !placed.contains_key(&keys[&s.id]))
                    .map(|s| (&keys[&s.id], s.kind()))
                    .collect();
                assert!(missing.is_empty(), "{missing:?}");
                assert_eq!(apply_layout(&mut doc, &keys, &placed), doc.shapes.len());
                // Notes swallow their own link; every other line has a drawing.
                let svg = render_svg(&jar, &text).unwrap();
                let drawn = drawn_links(&svg, &doc.relations, &keys);
                let plain = doc.relations.iter().filter(|r| r.kind != RelationKind::NoteLink);
                let lost: Vec<_> = plain
                    .filter(|r| !drawn.iter().any(|(id, _)| *id == r.id))
                    .map(|r| (&keys[&r.from], &keys[&r.to], &keys[&r.id]))
                    .collect();
                assert!(lost.is_empty(), "{engine}{lost:?}");
                for (id, link) in &drawn {
                    let r = doc.relations.iter().find(|r| &r.id == id).unwrap();
                    let (a, b) = (doc.shape(&r.from).unwrap(), doc.shape(&r.to).unwrap());
                    assert!(link.bent(a, b).is_some());
                }
            }
        }
    }

    /// Lines come from PlantUML's picture, follow their shapes, and give up
    /// once the shapes are somewhere else entirely.
    #[test]
    fn lines_follow_their_shapes() {
        let svg = r##"<svg><g font-family="sans-serif"><g class="entity" data-qualified-name="A" id="e1"><rect x="0" y="0" width="40" height="40" fill="#F1F1F1"/></g><g class="entity" data-qualified-name="B" id="e2"><rect x="0" y="140" width="40" height="40" fill="#F1F1F1"/></g><g class="link" data-entity-1="e2" data-entity-2="e1" id="l1" data-source-line="3" data-link-type="extension"><path d="M20,140 C20,110 20,90 20,58" style="stroke:#F00;stroke-width:1;stroke-dasharray:7,7;" fill="none" id="A-backto-B"/><polygon points="20,40,14,58,26,58,20,40" fill="none" style="stroke:#F00;stroke-width:1;"/><text x="21" y="95" fill="#000" font-size="13" textLength="20">a &lt; b</text></g></g></svg>"##;
        let mut doc = crate::model::default_project().active().clone();
        for (s, y) in doc.shapes.iter_mut().zip([0.0, 140.0]) {
            (s.x, s.y, s.w, s.h) = (0.0, y, 40.0, 40.0);
        }
        let keys = [("c1", "A"), ("c2", "B"), ("r1", "link:3")];
        let keys = keys.map(|(a, b)| (a.to_string(), b.to_string())).into();
        let (id, link) = drawn_links(svg, &doc.relations, &keys).remove(0);
        assert_eq!((id.as_str(), link.color, link.dash), ("r1", 0xff0000, Some((7.0, 7.0))));
        assert_eq!(link.texts[0].2, "a < b");
        assert_eq!(link.path[0], (20.0, 58.0), "starts at the `from` shape");

        let (a, b) = (&doc.shapes[0].clone(), &mut doc.shapes[1].clone());
        assert_eq!(link.bent(a, b).as_ref(), Some(&link), "nothing moved");
        b.x += 20.0;
        let bent = link.bent(a, b).unwrap();
        assert_eq!((bent.path[0], bent.path[3]), ((20.0, 58.0), (40.0, 140.0)));
        assert_ne!(bent.heads, link.heads, "the head turns with the line");
        assert_eq!(bent.polyline().last(), Some(&(40.0, 140.0)));
        b.x += 200.0;
        assert_eq!(link.bent(a, b), None);
        assert!(sprites(svg)[0].2.contains("sans-serif"));
    }

    #[test]
    fn validate_uses_plantuml() {
        let ok = validate("@startuml\nclass A\nA --> B\n@enduml", None);
        assert!(ok.is_empty(), "{ok:?}");
        assert!(validate("class A", None)[0].contains("@startuml"));
        if let Some(jar) = installed_jar(&Settings::default()) {
            let bad = validate("@startuml\nfoo bar baz -\n@enduml", Some(&jar));
            assert!(bad.iter().any(|i| i.starts_with("PlantUML: line")), "{bad:?}");
            // Sequence diagrams were dropped by the old parser; PlantUML takes them.
            let seq = "@startuml\nAlice -> Bob : hi\n@enduml";
            assert!(validate(seq, Some(&jar)).is_empty());
        }
    }
}
