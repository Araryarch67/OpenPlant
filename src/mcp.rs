//! `openplant --mcp`: Model Context Protocol server over stdio (newline-
//! delimited JSON-RPC 2.0), so coding agents can check, inspect, render and
//! open PlantUML through OpenPlant. No GUI is started in this mode.

use crate::model::Project;
use crate::plantuml::{GUIDE, generate_keyed, generate_plantuml, parse_plantuml};
use crate::services::renderer::svg_to_png;
use crate::services::renderer::{
    apply_layout, check, installed_jar, parse_layout, render_svg, validate,
};
use crate::services::settings::Settings;
use crate::workbench::{Workbench, fits_canvas};
use serde_json::{Value, json};
use std::io::{BufRead, Write};

pub fn serve() {
    let settings = Settings::load();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(req) => handle(&req, &settings),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null,
                "error": {"code": -32700, "message": format!("parse error: {e}")}})),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

const TEXT: &str = "PlantUML source, @startuml ... @enduml";
const PATH: &str = "Absolute path of a .puml file or an OpenPlant project (.json)";
const DIAGRAM: &str = "For a project: diagram name or id (default: the active diagram)";

const INSTRUCTIONS: &str = "OpenPlant is a UML editor that round-trips PlantUML. Workflow: call plantuml_guide once for the supported syntax; write with write_diagram (it validates first and refuses broken diagrams); look at the result with render_plantuml; call open_in_openplant once so the user sees it - the open window reloads by itself whenever write_diagram changes the file. To edit an existing diagram, read_diagrams first and keep its ' pos lines so the user's layout survives.";

fn tools() -> Value {
    let src = json!({
        "text": {"type": "string", "description": TEXT},
        "path": {"type": "string", "description": PATH},
        "diagram": {"type": "string", "description": DIAGRAM}});
    json!([
        {"name": "plantuml_guide",
         "description": "The PlantUML subset OpenPlant understands (elements, class members, relations, multiplicities, notes). Read it before writing a diagram.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "read_diagrams",
         "description": "Read a .puml file or every diagram of an OpenPlant project as PlantUML (with ' pos layout lines).",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string", "description": PATH}}, "required": ["path"]}},
        {"name": "write_diagram",
         "description": "Validate PlantUML, then save it: to a .puml file, or into one diagram of an OpenPlant project (.json; the diagram is created if missing). Without ' pos lines the diagram is laid out by PlantUML. Nothing is written if validation fails unless force is true. An OpenPlant window showing the file reloads automatically.",
         "inputSchema": {"type": "object", "properties": {
             "path": {"type": "string", "description": PATH},
             "text": {"type": "string", "description": TEXT},
             "diagram": {"type": "string", "description": DIAGRAM},
             "force": {"type": "boolean", "description": "Write even if validation reports problems"}},
           "required": ["path", "text"]}},
        {"name": "validate_plantuml",
         "description": "Check PlantUML (given as text, or read from path) with the real PlantUML engine: syntax errors with line numbers. Returns 'valid' or one problem per line.",
         "inputSchema": {"type": "object", "properties": src.clone()}},
        {"name": "parse_plantuml",
         "description": "Parse PlantUML the way the OpenPlant canvas does (diagrams with unsupported_lines are kept as text, not as shapes). Returns JSON: elements (label, kind, tool, parent, members) and relations (from, to, kind, label, multiplicities).",
         "inputSchema": {"type": "object", "properties": src.clone()}},
        {"name": "render_plantuml",
         "description": "Render PlantUML (text, or a file/project diagram from path) with the real PlantUML engine. Returns the picture as a PNG image so you can check it; with output_path writes .svg or .png there instead.",
         "inputSchema": {"type": "object", "properties": {
             "text": {"type": "string", "description": TEXT},
             "path": {"type": "string", "description": PATH},
             "diagram": {"type": "string", "description": DIAGRAM},
             "output_path": {"type": "string", "description": "Absolute path ending in .svg or .png"}}}},
        {"name": "open_in_openplant",
         "description": "Open a .puml or OpenPlant .json file in the OpenPlant editor window. Call once per file: the window then follows later write_diagram changes.",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string", "description": "Absolute file path"}}, "required": ["path"]}}
    ])
}

/// One JSON-RPC message in, at most one out (notifications get none).
pub fn handle(req: &Value, settings: &Settings) -> Option<Value> {
    let id = req.get("id")?.clone();
    let method = req["method"].as_str().unwrap_or("");
    let ok = |result: Value| Some(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    match method {
        "initialize" => ok(json!({
            "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "openplant", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS
        })),
        "ping" => ok(json!({})),
        "tools/list" => ok(json!({"tools": tools()})),
        "tools/call" => {
            let args = &req["params"]["arguments"];
            let (content, is_error) =
                match call(req["params"]["name"].as_str().unwrap_or(""), args, settings) {
                    Ok(c) => (c, false),
                    Err(e) => (vec![text_block(e)], true),
                };
            ok(json!({"content": content, "isError": is_error}))
        }
        _ => Some(json!({"jsonrpc": "2.0", "id": id,
            "error": {"code": -32601, "message": format!("unknown method {method}")}})),
    }
}

fn text_block(t: impl Into<String>) -> Value {
    json!({"type": "text", "text": t.into()})
}

fn is_project(path: &str) -> bool {
    path.to_lowercase().ends_with(".json")
}

fn load_project(path: &str) -> Result<Workbench, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let p: Project = serde_json::from_str(&raw)
        .map_err(|e| format!("{path}: not an OpenPlant project ({e})"))?;
    let mut wb = Workbench::new();
    wb.load_project(p);
    Ok(wb)
}

/// Diagram id in `wb` named or id'd `want` (case-insensitive name match).
fn find_diagram(wb: &Workbench, want: Option<&str>) -> Option<String> {
    let Some(w) = want else {
        return Some(wb.project.active_diagram_id.clone());
    };
    wb.project
        .diagrams
        .values()
        .find(|d| d.id == w || d.name.eq_ignore_ascii_case(w))
        .map(|d| d.id.clone())
}

/// PlantUML from `text`, or from the file / project diagram at `path`.
fn source(args: &Value) -> Result<String, String> {
    if let Some(t) = args["text"].as_str() {
        return Ok(t.to_string());
    }
    let path = args["path"].as_str().ok_or("give 'text' or 'path'")?;
    if !is_project(path) {
        return std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    }
    let wb = load_project(path)?;
    let want = args["diagram"].as_str();
    let id = find_diagram(&wb, want).ok_or_else(|| format!("no diagram {want:?} in {path}"))?;
    Ok(generate_plantuml(&wb.project.diagrams[&id]))
}

fn report(issues: &[String], jar: bool) -> String {
    let checked = if jar {
        "OpenPlant + PlantUML"
    } else {
        "OpenPlant only; PlantUML not installed"
    };
    if issues.is_empty() {
        format!("valid ({checked})")
    } else {
        format!("{}\n({checked})", issues.join("\n"))
    }
}

/// Lay out a doc with PlantUML when its text carries no ' pos lines.
fn auto_layout(doc: &mut crate::model::DiagramDoc, text: &str, jar: Option<&std::path::Path>) {
    let Some(jar) = jar else { return };
    if text.lines().any(|l| l.trim_start().starts_with("' pos ")) {
        return;
    }
    let (t, keys) = generate_keyed(doc);
    if let Ok(svg) = render_svg(jar, &t) {
        apply_layout(doc, &keys, &parse_layout(&svg));
    }
}

fn call(name: &str, args: &Value, settings: &Settings) -> Result<Vec<Value>, String> {
    let jar = installed_jar(settings);
    match name {
        "plantuml_guide" => Ok(vec![text_block(GUIDE)]),
        "read_diagrams" => {
            let path = args["path"].as_str().ok_or("missing 'path'")?;
            if !is_project(path) {
                let t = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
                return Ok(vec![text_block(t)]);
            }
            let wb = load_project(path)?;
            let out: Vec<String> = wb
                .project
                .diagrams
                .values()
                .map(|d| {
                    let active = if d.id == wb.project.active_diagram_id {
                        ", active"
                    } else {
                        ""
                    };
                    format!(
                        "## {} (id {}, {}{active})\n{}",
                        d.name,
                        d.id,
                        d.kind,
                        generate_plantuml(d)
                    )
                })
                .collect();
            Ok(vec![text_block(out.join("\n"))])
        }
        "write_diagram" => {
            let path = args["path"].as_str().ok_or("missing 'path'")?;
            let text = args["text"].as_str().ok_or("missing 'text'")?;
            let (issues, kind) = check(text, jar.as_deref());
            if !issues.is_empty() && !args["force"].as_bool().unwrap_or(false) {
                return Err(format!(
                    "Not written, fix these first (or pass force: true):\n{}",
                    report(&issues, jar.is_some())
                ));
            }
            let parsed = parse_plantuml(text);
            let on_canvas = fits_canvas(&parsed, kind.as_deref());
            let summary = if on_canvas {
                format!(
                    "{} elements, {} relations",
                    parsed.shapes.len(),
                    parsed.relations.len()
                )
            } else if parsed.skipped.is_empty() {
                "kept as text".to_string()
            } else {
                format!(
                    "kept as text, not as canvas shapes, because of: {}",
                    parsed.skipped.join(" | ")
                )
            };
            if is_project(path) {
                let exists = std::path::Path::new(path).exists();
                let mut wb = if exists {
                    load_project(path)?
                } else {
                    Workbench::new()
                };
                let want = args["diagram"].as_str();
                match find_diagram(&wb, want) {
                    Some(id) => wb.project.active_diagram_id = id,
                    // A new project's sample diagram becomes the asked one.
                    None if !exists => {
                        let id = wb.project.active_diagram_id.clone();
                        wb.rename_node(&id, want.unwrap_or("Main"));
                    }
                    None => {
                        wb.add_diagram("Class");
                        let id = wb.project.active_diagram_id.clone();
                        wb.rename_node(&id, want.unwrap_or("Main"));
                    }
                }
                // Loading renames the diagram to its title; the next write
                // must still find it under the name the agent knows.
                let name = (exists || want.is_some()).then(|| wb.project.active().name.clone());
                if wb.load_plantuml(text, kind.as_deref()) {
                    auto_layout(wb.project.active_mut(), text, jar.as_deref());
                }
                if let Some(name) = name {
                    let id = wb.project.active_diagram_id.clone();
                    wb.rename_node(&id, &name);
                }
                let json = serde_json::to_string_pretty(&wb.to_save()).map_err(|e| e.to_string())?;
                std::fs::write(path, json).map_err(|e| format!("{path}: {e}"))?;
                let name = wb.project.active().name.clone();
                Ok(vec![text_block(format!(
                    "wrote diagram \"{name}\" in {path} ({summary})\n{}",
                    report(&issues, jar.is_some())
                ))])
            } else {
                std::fs::write(path, text).map_err(|e| format!("{path}: {e}"))?;
                Ok(vec![text_block(format!(
                    "wrote {path} ({summary})\n{}",
                    report(&issues, jar.is_some())
                ))])
            }
        }
        "validate_plantuml" => {
            let issues = validate(&source(args)?, jar.as_deref());
            Ok(vec![text_block(report(&issues, jar.is_some()))])
        }
        "parse_plantuml" => {
            let p = parse_plantuml(&source(args)?);
            let label = |id: &str| {
                p.shapes
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.label.clone())
            };
            let elements: Vec<Value> = p
                .shapes
                .iter()
                .map(|s| {
                    json!({"label": s.label, "kind": format!("{:?}", s.kind()), "tool": s.tool,
                    "parent": s.parent_id.as_deref().and_then(label), "members": s.members})
                })
                .collect();
            let relations: Vec<Value> = p
                .relations
                .iter()
                .map(|r| json!({"from": label(&r.from), "to": label(&r.to), "kind": format!("{:?}", r.kind),
                    "label": r.label, "from_multiplicity": r.from_mult, "to_multiplicity": r.to_mult}))
                .collect();
            Ok(vec![text_block(
                json!({"title": p.title, "elements": elements, "relations": relations, "unsupported_lines": p.skipped}).to_string(),
            )])
        }
        "render_plantuml" => {
            let jar = jar
                .ok_or("PlantUML is not installed: open OpenPlant once and use its setup page.")?;
            let svg = render_svg(&jar, &source(args)?)?;
            match args["output_path"].as_str() {
                None => {
                    let png = svg_to_png(&svg, 1.0)?;
                    Ok(vec![
                        json!({"type": "image", "data": base64(&png), "mimeType": "image/png"}),
                        text_block("Rendered by PlantUML."),
                    ])
                }
                Some(p) => {
                    let bytes = if p.to_lowercase().ends_with(".png") {
                        svg_to_png(&svg, 1.0)?
                    } else {
                        svg.into_bytes()
                    };
                    std::fs::write(p, bytes).map_err(|e| format!("{p}: {e}"))?;
                    Ok(vec![text_block(format!("wrote {p}"))])
                }
            }
        }
        "open_in_openplant" => {
            let path = args["path"].as_str().ok_or("missing 'path'")?;
            if !std::path::Path::new(path).is_file() {
                return Err(format!("no such file: {path}"));
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            std::process::Command::new(exe)
                .arg(path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok(vec![text_block(format!(
                "opened {path} in OpenPlant; it reloads when the file changes"
            ))])
        }
        _ => Err(format!("unknown tool {name}")),
    }
}

/// Standard base64 (RFC 4648, padded) for MCP image content.
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() {
                A[(n >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rpc(method: &str, params: Value) -> Value {
        handle(
            &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}),
            &Settings::default(),
        )
        .unwrap()
    }

    #[test]
    fn handshake_list_and_call() {
        let init = rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
        assert_eq!(init["result"]["serverInfo"]["name"], "openplant");
        assert!(
            handle(
                &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                &Settings::default()
            )
            .is_none()
        );
        let names: Vec<String> = rpc("tools/list", json!({}))["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert!(names.contains(&"validate_plantuml".to_string()));
        let parsed = rpc(
            "tools/call",
            json!({"name": "parse_plantuml", "arguments": {"text": "@startuml\nclass A\nA --> B : x\n@enduml"}}),
        );
        let v: Value =
            serde_json::from_str(parsed["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(v["elements"].as_array().unwrap().len(), 2);
        assert_eq!(v["relations"][0]["label"], "x");
        let bad = rpc(
            "tools/call",
            json!({"name": "validate_plantuml", "arguments": {"text": "class A"}}),
        );
        assert!(
            bad["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("@startuml")
        );
        assert_eq!(rpc("nope", json!({}))["error"]["code"], -32601);
    }

    fn tool(name: &str, args: Value) -> (bool, String) {
        let r = rpc("tools/call", json!({"name": name, "arguments": args}));
        let text = r["result"]["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        (r["result"]["isError"].as_bool().unwrap(), text)
    }

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn write_read_project_and_puml() {
        let dir = std::env::temp_dir().join(format!("openplant-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let puml = dir.join("a.puml").to_string_lossy().to_string();
        let (err, msg) = tool("write_diagram", json!({"path": puml, "text": "class A"}));
        assert!(err && msg.contains("Not written"), "{msg}");
        assert!(!std::path::Path::new(&puml).exists());

        let proj = dir.join("p.json").to_string_lossy().to_string();
        let text = "@startuml\nclass \"Order\" as Order {\n  +pay(): bool\n}\nclass Item\nOrder \"1\" *-- \"1..*\" Item\n' pos Order: 300,40 tool=Class\n@enduml";
        let (err, msg) = tool(
            "write_diagram",
            json!({"path": proj, "text": text, "diagram": "Billing"}),
        );
        assert!(!err, "{msg}");
        let (_, read) = tool("read_diagrams", json!({"path": proj}));
        assert!(read.contains("## Billing"), "{read}");
        assert!(
            read.contains("+pay(): bool") && read.contains("\"1..*\""),
            "{read}"
        );
        assert!(read.contains("' pos Order: 300,40"), "layout kept: {read}");
        let (err, v) = tool(
            "validate_plantuml",
            json!({"path": proj, "diagram": "billing"}),
        );
        assert!(!err && v.starts_with("valid"), "{v}");
        assert_eq!(read.matches("## ").count(), 1, "no sample left: {read}");

        // A title doesn't rename the diagram: writing again hits the same one.
        let titled = text.replace("@startuml\n", "@startuml\ntitle Orders\n");
        for _ in 0..2 {
            let args = json!({"path": proj, "text": titled, "diagram": "Billing"});
            let (err, msg) = tool("write_diagram", args);
            assert!(!err, "{msg}");
        }
        let (_, read) = tool("read_diagrams", json!({"path": proj}));
        assert_eq!(read.matches("## ").count(), 1, "{read}");
        assert!(read.contains("## Billing") && read.contains("title Orders"));

        let (_, guide) = tool("plantuml_guide", json!({}));
        assert!(guide.contains("multiplicities"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
