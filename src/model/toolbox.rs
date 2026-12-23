//! Toolbox catalogue: tool groups, diagram kinds, default sizes.

use super::{RelationKind, ShapeKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Node,
    Edge,
}

pub struct ToolDef {
    pub label: &'static str,
    pub kind: ToolKind,
}

pub struct ToolGroup {
    pub name: &'static str,
    pub tools: &'static [ToolDef],
}

const fn n(label: &'static str) -> ToolDef {
    ToolDef {
        label,
        kind: ToolKind::Node,
    }
}
const fn e(label: &'static str) -> ToolDef {
    ToolDef {
        label,
        kind: ToolKind::Edge,
    }
}

pub const TOOL_GROUPS: &[ToolGroup] = &[
    ToolGroup {
        name: "Class",
        tools: &[
            n("Class"),
            n("Interface"),
            n("Abstract Class"),
            n("Enumeration"),
            n("Annotation"),
            n("Object"),
            e("Association"),
            e("Directed Association"),
            e("Aggregation"),
            e("Composition"),
            e("Dependency"),
            e("Generalization"),
            e("Realization"),
        ],
    },
    ToolGroup {
        name: "Use Case",
        tools: &[
            n("Actor"),
            n("Usecase"),
            e("Association"),
            e("Generalization"),
            e("Dependency"),
        ],
    },
    ToolGroup {
        name: "Container",
        tools: &[
            n("Package"),
            n("Folder"),
            n("Frame"),
            n("Rectangle"),
            n("Queue"),
            n("Cloud"),
            e("Dependency"),
        ],
    },
    ToolGroup {
        name: "Deployment",
        tools: &[
            n("Node"),
            n("Artifact"),
            n("Component"),
            n("Database"),
            n("Storage"),
            e("Dependency"),
        ],
    },
    ToolGroup {
        name: "Note",
        tools: &[n("Note"), e("Note Link")],
    },
];

/// What the toolbox offers on a sequence diagram.
pub const SEQUENCE_GROUPS: &[ToolGroup] = &[
    ToolGroup {
        name: "Participants",
        tools: &[
            n("Participant"),
            n("Actor"),
            n("Boundary"),
            n("Control"),
            n("Entity"),
            n("Database"),
            n("Collections"),
            n("Queue"),
        ],
    },
    ToolGroup {
        name: "Messages",
        tools: &[e("Message"), e("Reply"), e("Async Message")],
    },
    ToolGroup {
        name: "Fragments and notes",
        tools: &[
            n("Alternative"),
            n("Optional"),
            n("Loop"),
            n("Parallel"),
            n("Note"),
        ],
    },
];

/// A sequence tool and the PlantUML it writes.
#[derive(Clone, Copy, PartialEq)]
pub enum SeqTool {
    Participant(&'static str),
    Message(&'static str),
    Fragment(&'static str),
    Note,
}

pub fn seq_tool(label: &str) -> Option<SeqTool> {
    use SeqTool::*;
    Some(match label {
        "Participant" => Participant("participant"),
        "Actor" => Participant("actor"),
        "Boundary" => Participant("boundary"),
        "Control" => Participant("control"),
        "Entity" => Participant("entity"),
        "Database" => Participant("database"),
        "Collections" => Participant("collections"),
        "Queue" => Participant("queue"),
        "Message" => Message("->"),
        "Reply" => Message("-->"),
        "Async Message" => Message("->>"),
        "Alternative" => Fragment("alt"),
        "Optional" => Fragment("opt"),
        "Loop" => Fragment("loop"),
        "Parallel" => Fragment("par"),
        "Note" => Note,
        _ => return None,
    })
}

/// Diagram kinds the toolbox and PlantUML round-trip actually support.
pub const DIAGRAM_KINDS: &[&str] = &[
    "Class Diagram",
    "Use Case Diagram",
    "Component Diagram",
    "Deployment Diagram",
    "Package Diagram",
    "Object Diagram",
    "Sequence Diagram",
    "Activity Diagram",
    "State Diagram",
    "Timing Diagram",
];

/// Diagram kinds kept as PlantUML text (rendered by plantuml.jar), with
/// the starter script a new one gets. Canvas kinds return `None`.
pub fn text_template(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "Sequence" => {
            "@startuml\nactor User\nparticipant \"Web App\" as App\ndatabase DB\n\nUser -> App : login(user, pass)\nactivate App\nApp -> DB : find user\nDB --> App : user\nalt valid password\n  App --> User : welcome\nelse wrong password\n  App --> User : error\nend\ndeactivate App\n@enduml\n"
        }
        "Activity" => {
            "@startuml\nstart\n:Receive order;\nif (In stock?) then (yes)\n  :Ship order;\nelse (no)\n  :Back-order;\nendif\n:Send invoice;\nstop\n@enduml\n"
        }
        "State" => {
            "@startuml\n[*] --> Idle\nIdle --> Running : start\nRunning --> Paused : pause\nPaused --> Running : resume\nRunning --> Idle : stop\nRunning --> [*] : finish\n@enduml\n"
        }
        "Timing" => {
            "@startuml\nrobust \"Web Browser\" as WB\nconcise \"Web User\" as WU\n\n@0\nWU is Idle\nWB is Idle\n\n@100\nWU is Waiting\nWB is Processing\n\n@300\nWB is Waiting\n@enduml\n"
        }
        _ => return None,
    })
}

/// Toolbox group (index into `TOOL_GROUPS`) that fits a diagram kind.
pub fn tool_group_for(kind: &str) -> usize {
    match kind {
        "Use Case" => 1,
        "Package" => 2,
        "Component" | "Deployment" => 3,
        _ => 0,
    }
}

pub fn edge_kind(label: &str) -> Option<RelationKind> {
    Some(match label {
        "Association" => RelationKind::Association,
        "Directed Association" => RelationKind::DirectedAssociation,
        "Aggregation" => RelationKind::Aggregation,
        "Composition" => RelationKind::Composition,
        "Dependency" => RelationKind::Dependency,
        "Generalization" => RelationKind::Generalization,
        "Realization" => RelationKind::Realization,
        "Note Link" => RelationKind::NoteLink,
        _ => return None,
    })
}

pub fn is_edge_tool(label: &str) -> bool {
    edge_kind(label).is_some()
}

pub fn shape_kind(label: &str) -> ShapeKind {
    match label {
        "Interface" => ShapeKind::Interface,
        "Object" | "Rectangle" | "Queue" | "Cloud" | "Node" | "Artifact" | "Storage" => {
            ShapeKind::Box
        }
        "Actor" => ShapeKind::Actor,
        "Usecase" => ShapeKind::Usecase,
        "Package" | "Folder" | "Frame" => ShapeKind::Package,
        "Component" => ShapeKind::Component,
        "Database" => ShapeKind::Database,
        "Note" => ShapeKind::Note,
        _ => ShapeKind::Class,
    }
}

pub fn default_size(kind: ShapeKind) -> (f32, f32) {
    match kind {
        ShapeKind::Class | ShapeKind::Interface => (160.0, 96.0),
        ShapeKind::Actor => (120.0, 130.0),
        ShapeKind::Database => (160.0, 110.0),
        ShapeKind::Package => (180.0, 110.0),
        ShapeKind::Note => (160.0, 96.0),
        ShapeKind::Component => (170.0, 110.0),
        ShapeKind::Box => (180.0, 72.0),
        ShapeKind::Usecase => (170.0, 64.0),
    }
}

pub fn default_label(tool: &str, n: usize) -> String {
    let base: String = tool
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    let ok = base.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && base.chars().all(|c| c.is_ascii_alphanumeric());
    format!("{}{n}", if ok { base.as_str() } else { "Element" })
}
