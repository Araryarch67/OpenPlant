//! Parser/generator tests (sample round-trip and syntax forms).

use super::*;
use crate::model::*;

#[test]
fn parses_sample_and_round_trips() {
    let src = include_str!("../../sample-puml/enterprise-library-management.puml");
    let p = parse_plantuml(src);
    assert!(p.shapes.len() > 50, "shapes: {}", p.shapes.len());
    assert!(p.relations.len() > 60, "relations: {}", p.relations.len());
    assert!(p.title_text.as_deref().unwrap().contains('\n'));
    let doc = DiagramDoc {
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
    let again = parse_plantuml(&generate_plantuml(&doc));
    assert_eq!(again.shapes.len(), doc.shapes.len());
    assert_eq!(again.relations.len(), doc.relations.len());
}

#[test]
fn simple_class_relation() {
    let p = parse_plantuml("@startuml\nclass Shop\nclass Item\nShop --> Item : stocks\n@enduml");
    assert_eq!(p.shapes.len(), 2);
    assert_eq!(p.relations[0].label.as_deref(), Some("stocks"));
    assert_eq!(p.relations[0].kind, RelationKind::DirectedAssociation);
}

#[test]
fn docs_short_forms_and_arrows() {
    let p = parse_plantuml(
        "@startuml\n:User: as U\n(Login) as L\n[API] as A\n() \"Port\" as P\nabstract class Base\nenum Color\nU --> L : uses\nA <|-- Base\nBase *-- Color\nA ..> P\nL .> A\n@enduml",
    );
    let kind = |l: &str| {
        p.shapes
            .iter()
            .find(|s| s.label == l)
            .map(|s| s.kind())
            .unwrap()
    };
    assert_eq!(kind("User"), ShapeKind::Actor);
    assert_eq!(kind("Login"), ShapeKind::Usecase);
    assert_eq!(kind("API"), ShapeKind::Component);
    assert_eq!(kind("Port"), ShapeKind::Interface);
    let kinds: Vec<RelationKind> = p.relations.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        vec![
            RelationKind::DirectedAssociation,
            RelationKind::Generalization,
            RelationKind::Composition,
            RelationKind::Dependency,
            RelationKind::Dependency
        ]
    );
    // `A <|-- Base` points from Base to A.
    let g = &p.relations[1];
    let label = |id: &str| p.shapes.iter().find(|s| s.id == id).unwrap().label.clone();
    assert_eq!(
        (label(&g.from), label(&g.to)),
        ("Base".into(), "API".into())
    );
}

#[test]
fn notes_attach_and_positions_round_trip() {
    let src = "@startuml\npackage G {\n rectangle \"R\" as R\n}\nnote right of R\n  hello\nend note\n' pos R: 400,300\n@enduml";
    let p = parse_plantuml(src);
    let r = p.shapes.iter().find(|s| s.label == "R").unwrap();
    assert_eq!((r.x, r.y), (400.0, 300.0));
    let n = p
        .shapes
        .iter()
        .find(|s| s.kind() == ShapeKind::Note)
        .unwrap();
    assert_eq!(n.note_of.as_deref(), Some(r.id.as_str()));
    assert_eq!(n.label, "hello");
}

#[test]
fn class_bodies_and_member_lines() {
    let d = parse_plantuml(
        "@startuml\nclass User {\n  +name: String\n  --\n  +login(): bool\n}\nabstract class Base {\n  #id: int\n}\nUser : -age: int\nUser --|> Base\n@enduml",
    );
    assert!(d.skipped.is_empty(), "{:?}", d.skipped);
    let user = d.shapes.iter().find(|s| s.label == "User").unwrap();
    assert_eq!(
        user.members,
        ["+name: String", "--", "+login(): bool", "-age: int"]
    );
    let b = user.class_box();
    assert_eq!((b.attrs.len(), b.ops.len()), (2, 1));
    assert!(user.h >= b.min_h, "box grows to fit members");
    let base = d.shapes.iter().find(|s| s.label == "Base").unwrap();
    assert_eq!(base.members, ["#id: int"]);
    assert_eq!(d.relations.len(), 1);
}

#[test]
fn relation_multiplicities_round_trip() {
    let d = parse_plantuml(
        "@startuml\nclass A\nclass B\nclass \"Big C\" as C\nA \"1\" --> \"0..*\" B : owns\nB <-- \"*\" A\n\"Big C\" --> B\n@enduml",
    );
    assert!(d.skipped.is_empty(), "{:?}", d.skipped);
    let r = &d.relations[0];
    assert_eq!(
        (
            r.from_mult.as_deref(),
            r.to_mult.as_deref(),
            r.label.as_deref()
        ),
        (Some("1"), Some("0..*"), Some("owns"))
    );
    // Reversed arrow: the multiplicity stays with its end (A).
    let r = &d.relations[1];
    assert_eq!(
        (r.from_mult.as_deref(), r.to_mult.as_deref()),
        (Some("*"), None)
    );
    assert_eq!(
        d.relations[2].from_mult, None,
        "quoted names are not multiplicities"
    );
    let mut wb = crate::workbench::Workbench::new();
    let doc = wb.project.active_mut();
    doc.shapes = d.shapes.clone();
    doc.relations = d.relations.clone();
    let again = parse_plantuml(&generate_plantuml(wb.doc()));
    let mults = |v: &[Relation]| {
        v.iter()
            .map(|r| (r.from_mult.clone(), r.to_mult.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(mults(&again.relations), mults(&d.relations));
}

/// Whatever the canvas cannot hold must be reported, never dropped: the
/// caller then keeps the text as it is.
#[test]
fn unsupported_lines_are_never_dropped() {
    for t in [
        "class A extends B",
        "class A #red",
        "class A <<X>> <<Y>>",
        "class A { x }",
        "class Foo<T>",
        "class com.x.Y",
        "interface I extends J {\n+a()\n}",
        "usecase U {\n}",
        "A::x --> B::y",
        "com.x.Y --> Z",
        "note right : last",
        "class A\n@enduml\n@startuml\nclass B",
    ] {
        let p = parse_plantuml(&format!("@startuml\n{t}\n@enduml"));
        assert!(!p.skipped.is_empty(), "silently dropped: {t}");
    }
}

#[test]
fn declarations_round_trip() {
    let body = r##"class "Order Item" as OI <<Entity>> #fee2e2;line:e57474;text:67b0e8;line.dashed {
  +x
  --
  +y()
}
class "<size:20><font:Arial, sans-serif>Big\n<size:20><font:Arial, sans-serif>Two" as B
abstract class "Base" as Base <<Svc>>
node "Web" as W <<device>>
rectangle "Group" as G #dbeafe {
note right of OI #fefce8
  hi
end note
package "P" as P
}
OI o-- B
OI *-- "2" Base"##;
    let mut wb = crate::workbench::Workbench::new();
    for _ in 0..2 {
        let p = parse_plantuml(&format!("@startuml\n' my comment\n{body}\nB --o Base\n@enduml"));
        assert!(p.skipped.is_empty(), "{:?}", p.skipped);
        wb.replace_from_plantuml(p);
    }
    let text = generate_plantuml(wb.doc());
    for line in body.lines().filter(|l| !l.starts_with("note") && *l != "}") {
        assert!(text.contains(line.trim()), "{line}\n---\n{text}");
    }
    assert!(text.contains("' my comment"));
    assert!(text.contains("note right of OI #fefce8"), "{text}");
    assert!(text.contains("Base o-- B"), "diamond stays at Base: {text}");
    let jar = crate::services::renderer::installed_jar(&Default::default());
    let issues = crate::services::renderer::validate(&text, jar.as_deref());
    assert!(issues.is_empty(), "{issues:?}\n{text}");
}

#[test]
fn lone_actors_are_not_a_sequence_diagram() {
    let p = parse_plantuml("@startuml\nactor A\nactor B\nA --> B\n@enduml");
    let mut wb = crate::workbench::Workbench::new();
    wb.replace_from_plantuml(p);
    assert!(generate_plantuml(wb.doc()).contains("allowmixing"));
}
