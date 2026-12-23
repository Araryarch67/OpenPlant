//! Sequence diagrams edited on their picture.

use super::*;
use crate::app::raster::Rendered;
use crate::plantuml::sequence::{Item, Kind, Sequence};
use gpui_kit::TestAppContext;

const TEXT: &str = "@startuml\nactor User\nparticipant App\nUser -> App : hi\n@enduml\n";

/// Tests run without Java: this stands in for PlantUML's render of `text`.
fn drawn(ui: &mut Ui, text: &str) {
    let head = |line, key: &str, x: f32| Item {
        line,
        kind: Kind::Participant,
        key: key.into(),
        rects: vec![[x - 30.0, 0.0, 60.0, 30.0], [x - 30.0, 270.0, 60.0, 30.0]],
        at: x,
    };
    let message = Item {
        line: 3,
        kind: Kind::Message("User".into(), "App".into()),
        key: String::new(),
        rects: vec![[100.0, 80.0, 200.0, 20.0]],
        at: 100.0,
    };
    let seq = Sequence {
        text: text.into(),
        items: vec![head(1, "User", 100.0), head(2, "App", 300.0), message],
    };
    ui.update(|a, _, cx| {
        a.live = Some(Rendered {
            diagram: a.wb.project.active_diagram_id.clone(),
            full: Some((String::new(), (400.0, 300.0))),
            seq: Some(seq),
            parts: vec![],
            links: vec![],
            scale: 1.0,
            images: Default::default(),
        });
        cx.notify();
    });
}

fn open(cx: &mut TestAppContext) -> Ui<'_> {
    let mut ui = Ui::open(cx);
    ui.update(|a, _, _| {
        a.wb.add_diagram("Sequence");
        a.wb.set_source(TEXT.into());
    });
    drawn(&mut ui, TEXT);
    ui
}

fn at(ui: &mut Ui, x: f32, y: f32) -> Point<Pixels> {
    ui.read(|a| a.render_xf().unwrap().p(x, y))
}

fn source(ui: &mut Ui) -> String {
    ui.doc(|d| d.source.clone().unwrap())
}

#[gpui_kit::test]
fn drag_between_lifelines_adds_a_message(cx: &mut TestAppContext) {
    let mut ui = open(cx);
    let (a, b) = (at(&mut ui, 100.0, 200.0), at(&mut ui, 290.0, 200.0));
    ui.drag(a, b);
    assert!(source(&mut ui).contains("User -> App : hi\nUser -> App : message\n"));
    // Until PlantUML has drawn that, the old picture takes no edits.
    ui.drag(a, b);
    assert_eq!(source(&mut ui).matches("message").count(), 1);
    ui.press("ctrl-z");
    assert_eq!(source(&mut ui), TEXT);

    // Heads reorder, messages take new text, both can go.
    let (a, b) = (at(&mut ui, 300.0, 15.0), at(&mut ui, 20.0, 15.0));
    ui.drag(a, b);
    assert!(source(&mut ui).starts_with("@startuml\nparticipant App\nactor User\n"));
    ui.press("ctrl-z");
    let m = at(&mut ui, 200.0, 90.0);
    ui.double_click_at(m);
    ui.press("ctrl-a");
    ui.type_text("hello");
    ui.press("enter");
    assert!(source(&mut ui).contains("User -> App : hello\n"));
    ui.press("ctrl-z");
    ui.click_at(m, MouseButton::Left, Default::default());
    ui.click(id("seq-del"));
    assert!(!source(&mut ui).contains("->"));
}

#[gpui_kit::test]
fn sequence_tools_work_once_per_pick(cx: &mut TestAppContext) {
    let mut ui = open(cx);
    // Message: sender, then receiver.
    ui.click(id("tool-1-1"));
    let (a, b) = (at(&mut ui, 300.0, 200.0), at(&mut ui, 100.0, 200.0));
    ui.click_at(a, MouseButton::Left, Default::default());
    assert_eq!(source(&mut ui), TEXT, "one click only picks the sender");
    ui.click_at(b, MouseButton::Left, Default::default());
    assert!(source(&mut ui).contains("App --> User : message"));
    assert_eq!(ui.read(|a| a.wb.active_tool.clone()), "Select");
    ui.press("ctrl-z");

    ui.click(id("tool-0-5"));
    let p = at(&mut ui, 200.0, 200.0);
    ui.click_at(p, MouseButton::Left, Default::default());
    assert!(source(&mut ui).contains("actor User\ndatabase Database1\nparticipant App\n"));
    ui.press("ctrl-z");

    ui.click(id("tool-2-2"));
    ui.click_at(p, MouseButton::Left, Default::default());
    assert_eq!(source(&mut ui), TEXT, "nothing there to wrap");
    let m = at(&mut ui, 200.0, 90.0);
    ui.click_at(m, MouseButton::Left, Default::default());
    assert!(source(&mut ui).contains("loop condition\n  User -> App : hi\nend\n"));
    ui.press("ctrl-z");

    ui.click(id("tool-2-4"));
    ui.click_at(m, MouseButton::Left, Default::default());
    assert!(source(&mut ui).contains(": hi\nnote right : note\n"));
}

/// Kinds without on-picture editing say so instead of offering dead tools.
#[gpui_kit::test]
fn text_only_kinds_point_to_the_text(cx: &mut TestAppContext) {
    let mut ui = Ui::open(cx);
    ui.update(|a, _, _| a.wb.add_diagram("Activity"));
    assert!(!ui.exists("tool-0-0"));
    ui.click(id("toolbox-puml"));
    assert_eq!(ui.read(|a| a.wb.bottom_tab.clone()).as_deref(), Some("puml"));
}
