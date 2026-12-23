//! Workbench behaviour tests.

use super::*;

#[test]
fn undo_redo_add_shape() {
    let mut wb = Workbench::new();
    let before = wb.doc().shapes.len();
    wb.add_shape("Class", 10.0, 10.0, None);
    assert_eq!(wb.doc().shapes.len(), before + 1);
    assert!(wb.undo());
    assert_eq!(wb.doc().shapes.len(), before);
    assert!(wb.redo());
    assert_eq!(wb.doc().shapes.len(), before + 1);
}

#[test]
fn duplicate_keeps_internal_relations() {
    let mut wb = Workbench::new();
    wb.select_shapes(vec!["c1".into(), "c2".into()]);
    wb.duplicate_selection();
    assert_eq!(wb.doc().shapes.len(), 4);
    assert_eq!(wb.doc().relations.len(), 2);
}

#[test]
fn delete_relation_only() {
    let mut wb = Workbench::new();
    wb.select_relation("r1", false);
    wb.delete_selection();
    assert_eq!(wb.doc().relations.len(), 0);
    assert_eq!(wb.doc().shapes.len(), 2);
}

#[test]
fn cut_paste_and_undo_chain() {
    let mut wb = Workbench::new();
    wb.select_shapes(vec!["c1".into(), "c2".into()]);
    wb.cut_selection();
    assert!(wb.doc().shapes.is_empty());
    assert!(wb.doc().relations.is_empty());
    wb.paste();
    assert_eq!(wb.doc().shapes.len(), 2);
    assert_eq!(
        wb.doc().relations.len(),
        1,
        "internal relation is pasted too"
    );
    wb.undo();
    assert!(wb.doc().shapes.is_empty());
    wb.undo();
    assert_eq!(wb.doc().shapes.len(), 2);
    assert!(!wb.can_undo() || wb.doc().shapes.len() == 2);
}

#[test]
fn align_distribute_and_sizes() {
    let mut wb = Workbench::new();
    wb.add_shape("Class", 300.0, 500.0, None);
    wb.select_all();
    wb.align(AlignMode::Left);
    let xs: Vec<f32> = wb.doc().shapes.iter().map(|s| s.x).collect();
    assert!(xs.iter().all(|x| *x == xs[0]));
    wb.align(AlignMode::SameW);
    let w0 = wb.doc().shapes[0].w;
    assert!(wb.doc().shapes.iter().all(|s| s.w == w0));
    wb.align(AlignMode::DistV);
    let mut ys: Vec<(f32, f32)> = wb.doc().shapes.iter().map(|s| (s.y, s.h)).collect();
    ys.sort_by(|a, b| a.0.total_cmp(&b.0));
    let gaps: Vec<f32> = ys.windows(2).map(|w| w[1].0 - (w[0].0 + w[0].1)).collect();
    assert!((gaps[0] - gaps[1]).abs() < 1.5, "even gaps {gaps:?}");
}

#[test]
fn reorder_nudge_resize_size_copy() {
    let mut wb = Workbench::new();
    wb.select_shapes(vec!["c1".into()]);
    wb.reorder(true, false);
    assert_eq!(wb.doc().shapes.last().unwrap().id, "c1");
    wb.reorder(false, true);
    assert_eq!(wb.doc().shapes[0].id, "c1");
    let (x, y) = (
        wb.doc().shape("c1").unwrap().x,
        wb.doc().shape("c1").unwrap().y,
    );
    wb.nudge(16.0, -1.0);
    let s = wb.doc().shape("c1").unwrap();
    assert_eq!((s.x, s.y), (x + 16.0, y - 1.0));
    wb.resize_selected(10.0, 5.0);
    let s = wb.doc().shape("c1").unwrap().clone();
    wb.copy_size();
    wb.select_shapes(vec!["c2".into()]);
    wb.paste_size();
    let t = wb.doc().shape("c2").unwrap();
    assert_eq!((t.w, t.h), (s.w, s.h));
}

#[test]
fn diagrams_add_switch_delete() {
    let mut wb = Workbench::new();
    wb.add_diagram("Package");
    assert_eq!(wb.project.diagrams.len(), 2);
    let new_id = wb.project.active_diagram_id.clone();
    assert!(wb.doc().shapes.is_empty());
    wb.add_shape("Actor", 0.0, 0.0, None);
    assert!(wb.project.root.find(&new_id).unwrap().children.len() == 1);
    wb.activate_diagram("diag1");
    assert_eq!(wb.doc().shapes.len(), 2);
    wb.delete_diagram(&new_id);
    assert_eq!(wb.project.diagrams.len(), 1);
    wb.delete_diagram("diag1");
    assert_eq!(wb.project.diagrams.len(), 1, "last diagram is kept");
}

#[test]
fn rename_and_styles() {
    let mut wb = Workbench::new();
    wb.rename_node("c1", "Client");
    assert_eq!(wb.doc().shape("c1").unwrap().label, "Client");
    assert_eq!(wb.project.root.find("c1").unwrap().name, "Client");
    wb.select_shapes(vec!["c1".into()]);
    wb.set_style(|s| s.fill = Some("#ff0000".into()));
    assert_eq!(
        wb.doc()
            .shape("c1")
            .unwrap()
            .style
            .as_ref()
            .unwrap()
            .fill
            .as_deref(),
        Some("#ff0000")
    );
    wb.clear_style();
    assert!(wb.doc().shape("c1").unwrap().style.is_none());
    wb.undo();
    assert!(wb.doc().shape("c1").unwrap().style.is_some());
}

#[test]
fn container_moves_and_deletes_with_children() {
    let mut wb = Workbench::new();
    let p = crate::plantuml::parse_plantuml(
        "@startuml\npackage P {\n class A\n class B\n}\nclass C\nA --> C\n@enduml",
    );
    wb.replace_from_plantuml(p);
    let pkg = wb
        .doc()
        .shapes
        .iter()
        .find(|s| s.label == "P")
        .unwrap()
        .id
        .clone();
    let set = wb.drag_set(&[pkg.clone()]);
    assert_eq!(set.len(), 3);
    wb.select_shapes(vec![pkg]);
    wb.delete_selection();
    assert_eq!(wb.doc().shapes.len(), 1);
    assert!(wb.doc().relations.is_empty());
}

#[test]
fn tab_cycles_selection() {
    let mut wb = Workbench::new();
    wb.select_step(true);
    assert_eq!(wb.selected_shapes, vec!["c1".to_string()]);
    wb.select_step(true);
    assert_eq!(wb.selected_shapes, vec!["c2".to_string()]);
    wb.select_step(true);
    assert_eq!(wb.selected_shapes, vec!["c1".to_string()]);
    wb.select_step(false);
    assert_eq!(wb.selected_shapes, vec!["c2".to_string()]);
}

/// Everything the toolbox can drop or draw must come out as PlantUML that
/// OpenPlant re-reads losslessly and (with a jar) real PlantUML accepts.
/// Text-only kinds (and any script the canvas can't hold) are kept verbatim,
/// never trimmed to the parser's subset, and their starters render.
#[test]
fn text_diagrams_are_kept_verbatim() {
    use crate::plantuml::generate_plantuml;
    use crate::services::renderer::{diagram_type, installed_jar, validate};
    let jar = installed_jar(&crate::services::settings::Settings::default());
    let mut wb = Workbench::new();
    for kind in ["Sequence", "Activity", "State", "Timing"] {
        wb.add_diagram(kind);
        let text = generate_plantuml(wb.doc());
        assert!(text.starts_with("@startuml"), "{kind}");
        assert!(validate(&text, jar.as_deref()).is_empty(), "{kind}: {text}");
    }
    let seq = "@startuml\nactor User\nUser -> App : hi\nactivate App\n@enduml\n";
    let kind = jar.as_deref().and_then(|j| diagram_type(j, seq));
    if jar.is_some() {
        assert_eq!(kind.as_deref(), Some("SEQUENCE"));
    }
    assert!(!wb.load_plantuml(seq, kind.as_deref()));
    assert_eq!(generate_plantuml(wb.doc()), seq);
    // Parses cleanly, but PlantUML calls it a sequence: stays text.
    assert!(!wb.load_plantuml("@startuml\nAlice -> Bob\n@enduml", Some("SEQUENCE")));
    let class = "@startuml\nclass A\nA --> B\n@enduml";
    assert!(wb.load_plantuml(class, Some("CLASS")));
    assert!(wb.doc().source.is_none());
    assert_eq!(wb.doc().shapes.len(), 2);
    assert!(wb.undo());
    assert_eq!(generate_plantuml(wb.doc()), "@startuml\nAlice -> Bob\n@enduml", "undo restores the text");
}

#[test]
fn toolbox_diagram_is_valid_plantuml() {
    use crate::model::toolbox::{TOOL_GROUPS, ToolKind};
    use crate::plantuml::{generate_plantuml, parse_plantuml};
    use crate::services::renderer::{installed_jar, validate};
    let mut wb = Workbench::new();
    let mut nodes = vec![];
    let mut edges = vec![];
    for t in TOOL_GROUPS.iter().flat_map(|g| g.tools) {
        match t.kind {
            ToolKind::Node if !nodes.contains(&t.label) => nodes.push(t.label),
            ToolKind::Edge if !edges.contains(&t.label) => edges.push(t.label),
            _ => {}
        }
    }
    let ids: Vec<String> = nodes
        .iter()
        .enumerate()
        .map(|(i, t)| wb.add_shape(t, i as f32 * 50.0, 0.0, None))
        .collect();
    for (i, e) in edges.iter().enumerate() {
        assert!(wb.add_relation(&ids[i], &ids[i + 1], e), "{e}");
    }
    let rid = wb.doc().relations[0].id.clone();
    wb.set_relation_label(&rid, "uses: \"x\"");
    // Class-family shapes carry members through PlantUML too.
    for id in &ids {
        if matches!(
            wb.doc().shape(id).unwrap().kind(),
            crate::model::ShapeKind::Class | crate::model::ShapeKind::Interface
        ) {
            wb.set_members(id, "+name: String\n-count: int\n+save(): void");
        }
    }
    let text = generate_plantuml(wb.doc());
    let again = parse_plantuml(&text);
    assert!(again.skipped.is_empty(), "{:?}\n{text}", again.skipped);
    assert_eq!(again.shapes.len(), wb.doc().shapes.len(), "{text}");
    let kinds = |v: &[crate::model::Relation]| v.iter().map(|r| r.kind).collect::<Vec<_>>();
    assert_eq!(
        kinds(&again.relations),
        kinds(&wb.doc().relations),
        "{text}"
    );
    for (a, b) in again.shapes.iter().zip(&wb.doc().shapes) {
        assert_eq!(
            (a.kind(), &a.label, &a.members),
            (b.kind(), &b.label, &b.members),
            "{text}"
        );
    }
    let jar = installed_jar(&crate::services::settings::Settings::default());
    let issues = validate(&text, jar.as_deref());
    assert!(issues.is_empty(), "{issues:?}\n{text}");
}

#[test]
fn parallel_relations_fan_out() {
    let mut wb = Workbench::new();
    assert!(wb.add_relation("c1", "c2", "Dependency"));
    let doc = wb.doc();
    let a = crate::canvas::relation_route(doc, &doc.relations[0]).unwrap();
    let b = crate::canvas::relation_route(doc, &doc.relations[1]).unwrap();
    assert_ne!(a.pts, b.pts, "two c1-c2 relations must not overlap");
}

#[test]
fn default_edge_and_toolbox_follow_kinds() {
    let mut wb = Workbench::new();
    let actor = wb.add_shape("Actor", 0.0, 400.0, None);
    let uc = wb.add_shape("Usecase", 300.0, 400.0, None);
    let note = wb.add_shape("Note", 600.0, 400.0, None);
    assert_eq!(wb.default_edge(&actor, &uc), "Association");
    assert_eq!(wb.default_edge("c1", &note), "Note Link");
    assert_eq!(wb.default_edge("c1", "c2"), "Directed Association");
    wb.add_diagram("Use Case");
    assert_eq!(&wb.open_groups[..4], &[false, true, false, false]);
}

/// An actor (or class) can be connected to every element of the toolbox, and
/// PlantUML accepts the result.
#[test]
fn connected_elements_of_every_kind_are_valid() {
    use crate::model::toolbox::{TOOL_GROUPS, ToolKind};
    use crate::services::renderer::{installed_jar, validate};
    let jar = installed_jar(&Default::default());
    for source in ["Actor", "Class", "Package", "Usecase"] {
        let mut wb = Workbench::new();
        let from = wb.add_shape(source, 0.0, 0.0, None);
        let tools: Vec<&str> = TOOL_GROUPS
            .iter()
            .flat_map(|g| g.tools)
            .filter(|t| t.kind == ToolKind::Node)
            .map(|t| t.label)
            .collect();
        for tool in &tools {
            wb.add_connected(&from, tool, 300.0, 300.0);
        }
        assert_eq!(wb.doc().relations.len(), tools.len() + 1);
        let text = crate::plantuml::generate_plantuml(wb.doc());
        let issues = validate(&text, jar.as_deref());
        assert!(issues.is_empty(), "{source}: {issues:?}\n{text}");
    }
}
