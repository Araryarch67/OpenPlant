//! PlantUML subset: parse into shapes/relations (with grouped layout) and
//! generate back.

mod generate;
mod layout;
mod lexicon;
mod parse;
pub mod sequence;

pub(crate) use generate::*;
pub(crate) use layout::*;
pub(crate) use lexicon::*;
pub(crate) use parse::*;

use crate::model::{Relation, Shape};

pub struct ParsedDiagram {
    pub shapes: Vec<Shape>,
    pub relations: Vec<Relation>,
    /// Flattened title (diagram name).
    pub title: Option<String>,
    /// Title as written, may span lines.
    pub title_text: Option<String>,
    pub preamble: Vec<String>,
    pub legend: Vec<String>,
    /// Lines the parser did not understand (dropped from the canvas).
    pub skipped: Vec<String>,
}

#[cfg(test)]
mod tests;

/// The PlantUML subset OpenPlant round-trips; shared by the AI agent and MCP.
pub const GUIDE: &str = r#"Any valid PlantUML diagram works (sequence, activity, state, timing, ...): OpenPlant keeps it as text and renders it with the official PlantUML engine.
For class / use case / component / deployment diagrams, stay inside this subset so they also become editable shapes on the OpenPlant canvas (one line outside it keeps the whole diagram as text):
- Wrap everything in @startuml ... @enduml.
- Elements: class, interface, abstract class, enum, annotation, object, actor, usecase, component, database, rectangle, node, artifact, cloud, queue, storage, folder, frame, package. Declare each as: keyword "Display Name" as Alias  (Alias: letters, digits, underscore).
- Class members go in braces, one per line, with visibility + - # ~ ; a line with ( ) is an operation:
    class "Order" as Order {
      -total: Money
      +pay(): bool
    }
  Enum values are plain lines inside the braces. `Alias : +member` also adds one member.
- Groups: package "Name" as Alias { ... } (also rectangle, component, database, node, folder, frame, cloud). Close with } on its own line.
- Relations, one per line, using aliases: A --> B, A -- B, A --|> B (generalization), A ..|> B (realization), A ..> B (dependency), A o-- B (aggregation), A *-- B (composition), A .. B (note link).
  `class A<T> extends B implements C`, dotted names (com.shop.Order) and arrows with a direction or color (-left->, -[#red]->) work too.
  Optional label after a colon: A --> B : places. Optional multiplicities in quotes next to the arrow: A "1" --> "0..*" B.
- Notes: note right of Alias (or left/top/bottom), body lines, then end note; or on one line: note right of Alias : text.
- One <<stereotype>> and a hex color may follow a declaration: class "Order" as Order <<entity>> #fee2e2 (full form #fill;line:hex;text:hex;line.dashed).
- Optional: title, left to right direction, skinparam lines.
- When classes/interfaces/enums appear together with actors, usecases, components or other non-class elements, add the line: allowmixing
- Lines starting with ' pos are OpenPlant layout comments: keep them when editing so shapes stay where the user put them.
- On the canvas subset, avoid !include and named colors on elements."#;
