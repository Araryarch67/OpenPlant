//! Diagram management and PlantUML import.

use super::*;
use crate::model::*;
use crate::plantuml::ParsedDiagram;

impl Workbench {
    pub fn activate_diagram(&mut self, id: &str) {
        if self.project.diagrams.contains_key(id) {
            self.project.active_diagram_id = id.to_string();
            self.select_none();
            self.focus_toolbox();
        }
    }

    /// Open the toolbox group that fits the active diagram, fold the other
    /// shape groups (Note stays as the user left it).
    pub fn focus_toolbox(&mut self) {
        let g = crate::model::toolbox::tool_group_for(&self.doc().kind);
        let last = self.open_groups.len().saturating_sub(1);
        for (i, open) in self.open_groups.iter_mut().enumerate() {
            if i != last {
                *open = i == g;
            }
        }
    }

    pub fn add_diagram(&mut self, kind: &str) {
        self.checkpoint();
        let id = nid("diag");
        let n = self.project.diagrams.len() + 1;
        let name = if kind == "Class" {
            format!("Main {n}")
        } else {
            format!("{kind} {n}")
        };
        if let Some(model) = self.project.root.children.first_mut() {
            model.children.push(ModelNode {
                id: id.clone(),
                name: name.clone(),
                kind: NodeKind::Diagram,
                children: vec![],
            });
        }
        self.project.diagrams.insert(
            id.clone(),
            DiagramDoc {
                id: id.clone(),
                name,
                kind: kind.into(),
                shapes: vec![],
                relations: vec![],
                preamble: None,
                legend: None,
                title: None,
                source: crate::model::toolbox::text_template(kind).map(String::from),
            },
        );
        self.project.active_diagram_id = id.clone();
        self.selected_node = Some(id);
        self.select_none();
        self.focus_toolbox();
        self.touch();
    }

    pub fn delete_diagram(&mut self, id: &str) {
        if self.project.diagrams.len() <= 1 || !self.project.diagrams.contains_key(id) {
            return;
        }
        self.checkpoint();
        self.project.diagrams.remove(id);
        self.project.root.drop_ids(&[id.to_string()]);
        if self.project.active_diagram_id == id {
            self.project.active_diagram_id = self.project.diagrams.keys().next().unwrap().clone();
        }
        self.selected_node = Some(self.project.active_diagram_id.clone());
        self.select_none();
        self.touch();
    }

    pub fn replace_from_plantuml(&mut self, parsed: ParsedDiagram) {
        self.checkpoint();
        let doc = self.project.active_mut();
        doc.shapes = parsed.shapes;
        doc.relations = parsed.relations;
        doc.preamble = Some(parsed.preamble);
        doc.legend = Some(parsed.legend);
        doc.title = parsed.title_text;
        doc.source = None;
        let did = doc.id.clone();
        if let Some(t) = parsed.title
            && self.project.active().name != t
        {
            self.rename_node(&did, &t);
        }
        self.sync_nodes();
        self.select_none();
        self.touch();
    }

    /// Keeps `text` verbatim as the diagram (nothing the canvas can't hold
    /// gets dropped); plantuml.jar renders it.
    /// `kind`: the diagram kind to show for it (e.g. "Sequence").
    pub fn replace_with_source(&mut self, text: &str, title: Option<String>, kind: Option<String>) {
        self.checkpoint();
        let doc = self.project.active_mut();
        doc.shapes.clear();
        doc.relations.clear();
        doc.preamble = None;
        doc.legend = None;
        doc.title = None;
        doc.source = Some(text.to_string());
        if let Some(k) = kind {
            doc.kind = k;
        }
        let did = doc.id.clone();
        if let Some(t) = title
            && self.project.active().name != t
        {
            self.rename_node(&did, &t);
        }
        self.sync_nodes();
        self.select_none();
        self.touch();
    }

    /// Text the canvas can't round-trip goes in as source, the rest is parsed
    /// onto the canvas. `plantuml_type` is PlantUML's verdict
    /// (`renderer::diagram_type`): only CLASS and DESCRIPTION diagrams fit the
    /// canvas (`A -> B` alone is a sequence diagram to PlantUML). True when
    /// it was parsed.
    pub fn load_plantuml(&mut self, text: &str, plantuml_type: Option<&str>) -> bool {
        let parsed = crate::plantuml::parse_plantuml(text);
        let canvas_type = plantuml_type.is_none_or(|t| matches!(t, "CLASS" | "DESCRIPTION"));
        if !canvas_type || parsed.shapes.is_empty() || !parsed.skipped.is_empty() {
            // SEQUENCE -> "Sequence", like the kinds in the diagram picker.
            let kind = plantuml_type.filter(|t| *t != "DESCRIPTION").map(|t| {
                let t = t.to_lowercase();
                t[..1].to_uppercase() + &t[1..]
            });
            self.replace_with_source(text, parsed.title, kind);
            return false;
        }
        self.replace_from_plantuml(parsed);
        true
    }
}
