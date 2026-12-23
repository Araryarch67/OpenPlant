//! Root view state: owns the workbench, the canvas interaction state and
//! command dispatch. Region rendering lives in `ui`.

mod dispatch;
mod editing;
mod files;
mod palette;
mod pointer;
mod props;
pub(crate) mod raster;
pub(crate) mod sequence;
mod sync;
mod view;

use crate::canvas::*;
use crate::services::settings::Settings;
use crate::workbench::*;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

pub enum Drag {
    None,
    Pan {
        sx: f32,
        sy: f32,
        px: f32,
        py: f32,
        moved: bool,
        right: bool,
    },
    Move {
        origins: Vec<(String, f32, f32)>,
        sx: f32,
        sy: f32,
        moved: bool,
        clone: bool,
        click: String,
        was_selected: bool,
    },
    Rubber {
        sx: f32,
        sy: f32,
        cx: f32,
        cy: f32,
        additive: bool,
    },
    Resize {
        id: String,
        handle: Handle,
        orig: (f32, f32, f32, f32),
        sx: f32,
        sy: f32,
        started: bool,
    },
    Connect {
        from: String,
        cx: f32,
        cy: f32,
        target: Option<String>,
    },
    MiniMap,
    Splitter {
        left: bool,
        sx: f32,
        w0: f32,
    },
    DrawerEdge {
        sy: f32,
        h0: f32,
    },
}

#[derive(Clone, PartialEq)]
pub enum EditTarget {
    Shape(String),
    Relation(String),
    /// A new attribute (or, when true, method) of a class.
    NewMember(String, bool),
    /// A line of a sequence diagram (and the participant it names).
    Sequence(usize, String),
}

pub struct Editing {
    pub target: EditTarget,
    pub input: Entity<InputState>,
    _sub: Subscription,
}

#[derive(Clone)]
pub struct CtxMenu {
    pub x: f32,
    pub y: f32,
    pub wx: f32,
    pub wy: f32,
    pub shape: Option<String>,
    pub sub: Option<u8>,
    /// A connect arrow was dropped on blank canvas: the menu asks which
    /// element to create and connect from this shape.
    pub connect_from: Option<String>,
}

pub struct PaletteState {
    pub input: Entity<InputState>,
    pub idx: usize,
    _sub: Subscription,
}

/// Inputs bound to the property editor for the selected model node.
pub struct PropInputs {
    pub node: Option<String>,
    pub fields: Vec<(&'static str, Entity<InputState>)>,
    pub doc: Option<Entity<TextareaState>>,
    /// Class members, one per line (class-family shapes only).
    pub members: Option<Entity<TextareaState>>,
    pub font_size: Option<Entity<InputState>>,
    _subs: Vec<Subscription>,
}

#[derive(Clone)]
pub struct ToolDrag(pub String);

pub struct DragGhost(pub String);

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(crate::theme::c(crate::theme::RAISED))
            .border_1()
            .border_color(crate::theme::c(crate::theme::BLUE))
            .text_color(crate::theme::c(crate::theme::FG))
            .text_size(px(12.))
            .child(self.0.clone())
    }
}

pub struct OpenPlant {
    pub wb: Workbench,
    pub settings: Settings,
    pub focus: FocusHandle,
    pub canvas_focus: FocusHandle,
    /// Canvas element bounds in window coordinates (x, y, w, h).
    pub canvas_bounds: Rc<Cell<(f32, f32, f32, f32)>>,
    /// PlantUML render area, and its zoom (1 = fitted) and pan.
    pub render_bounds: Rc<Cell<(f32, f32, f32, f32)>>,
    pub render_zoom: f32,
    pub render_pan: (f32, f32),
    /// Selected in a sequence diagram: diagram id, source line, participant.
    pub seq_sel: Option<(String, usize, String)>,
    pub seq_drag: Option<sequence::SeqDrag>,
    /// The next render is for an edit made on the picture: no typing pause.
    pub live_now: bool,
    pub drag: Drag,
    pub hover: Option<String>,
    pub pending_from: Option<String>,
    pub space_down: bool,
    /// Last pointer position (window coordinates).
    pub mouse: (f32, f32),
    pub cursor: CursorStyle,
    pub open_menu: Option<usize>,
    pub ctx_menu: Option<CtxMenu>,
    pub palette: Option<PaletteState>,
    pub shortcuts_open: bool,
    pub editing: Option<Editing>,
    pub explorer_search: Entity<InputState>,
    pub tool_search: Entity<InputState>,
    pub explorer_sorted: bool,
    pub collapsed: HashSet<String>,
    pub closed_sections: HashSet<&'static str>,
    pub prop: PropInputs,
    pub open_dropdown: Option<&'static str>,
    pub color_pop: Option<&'static str>,
    pub picker_for: Option<&'static str>,
    pub puml_input: Entity<TextareaState>,
    pub puml_auto: bool,
    pub puml_follow: bool,
    pub puml_status: String,
    pub puml_last_set: String,
    pub puml_task: Option<Task<()>>,
    /// Latest plantuml.jar render, the text it was asked for, and
    /// PlantUML's error for that text, if any.
    pub live: Option<raster::Rendered>,
    pub live_text: String,
    pub live_err: Option<String>,
    pub live_task: Option<Task<()>>,
    /// Re-raster at a new zoom: the scale asked for (0 = none in flight).
    pub raster_want: f32,
    pub raster_task: Option<Task<()>>,
    /// First-run page: install PlantUML (Java + plantuml.jar).
    pub setup_open: bool,
    pub setup_java: Option<bool>,
    pub setup_busy: bool,
    pub setup_msg: String,
    /// File shown in the window, followed for outside changes (e.g. MCP agents).
    pub watch: Option<files::Watch>,
    /// Project state last loaded or saved; differs once there are unsaved edits.
    pub clean: String,
    pub load_task: Option<Task<()>>,
    /// The "save your changes?" question is on screen.
    pub asking: bool,
    pub md_input: Entity<TextareaState>,
    pub md_preview: bool,
    pub md_doc: String,
    pub ai: crate::services::ai::AiState,
    /// Fit the view once the canvas has been laid out (after open/import).
    pub pending_fit: bool,
    /// Canvas size of the last automatic fit; while set, a resized canvas is
    /// re-fitted. Cleared as soon as the user pans or zooms.
    pub auto_fit: Option<(f32, f32)>,
    _subs: Vec<Subscription>,
}

impl OpenPlant {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load();
        let mut wb = Workbench::new();
        wb.sidebar_w = settings.sidebar_w;
        wb.navigator_w = settings.navigator_w;
        wb.drawer_h = settings.drawer_h;
        let explorer_search = cx.new(|cx| InputState::new(window, cx).placeholder("search"));
        let tool_search = cx.new(|cx| InputState::new(window, cx).placeholder("Find an element"));
        let puml_input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(
                "@startuml\nclass Customer\nclass Order\nCustomer --> Order : places\n@enduml",
            )
        });
        let md_input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("Write markdown documentation...")
        });
        let ai = crate::services::ai::AiState::new(&settings, window, cx);
        let mut subs = vec![];
        for search in [&explorer_search, &tool_search] {
            subs.push(cx.subscribe_in(search, window, |_, _, _: &InputEvent, _, cx| cx.notify()));
        }
        subs.push(cx.subscribe_in(
            &puml_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.schedule_puml(window, cx);
                }
            },
        ));
        subs.push(
            cx.subscribe_in(&md_input, window, |this, inp, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let id = this.wb.project.active_diagram_id.clone();
                    let v = inp.read(cx).value().to_string();
                    this.md_doc = v.clone();
                    this.wb.node_docs.insert(id, v);
                    this.wb.project.modified = true;
                }
            }),
        );
        let focus = cx.focus_handle();
        let canvas_focus = cx.focus_handle();
        window.focus(&canvas_focus, cx);
        let setup_open =
            !cfg!(test) && crate::services::renderer::installed_jar(&settings).is_none();
        let mut this = Self {
            wb,
            settings,
            focus,
            canvas_focus,
            canvas_bounds: Rc::new(Cell::new((0.0, 0.0, 0.0, 0.0))),
            render_bounds: Rc::new(Cell::new((0.0, 0.0, 0.0, 0.0))),
            render_zoom: 1.0,
            render_pan: (0.0, 0.0),
            seq_sel: None,
            seq_drag: None,
            live_now: false,
            drag: Drag::None,
            hover: None,
            pending_from: None,
            space_down: false,
            mouse: (0.0, 0.0),
            cursor: CursorStyle::Arrow,
            open_menu: None,
            ctx_menu: None,
            palette: None,
            shortcuts_open: false,
            editing: None,
            explorer_search,
            tool_search,
            explorer_sorted: false,
            collapsed: HashSet::new(),
            closed_sections: HashSet::new(),
            prop: PropInputs {
                node: None,
                fields: vec![],
                doc: None,
                members: None,
                font_size: None,
                _subs: vec![],
            },
            open_dropdown: None,
            color_pop: None,
            picker_for: None,
            puml_input,
            puml_auto: true,
            puml_follow: true,
            puml_status: String::new(),
            puml_last_set: String::new(),
            puml_task: None,
            live: None,
            raster_want: 0.0,
            raster_task: None,
            live_text: String::new(),
            live_err: None,
            live_task: None,
            setup_open,
            setup_java: None,
            setup_busy: false,
            setup_msg: String::new(),
            watch: None,
            clean: String::new(),
            load_task: None,
            asking: false,
            md_input,
            md_preview: false,
            md_doc: String::new(),
            ai,
            pending_fit: false,
            auto_fit: None,
            _subs: subs,
        };
        this.mark_clean();
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| {
                let close = !this.is_dirty();
                if !close {
                    this.run("app.quit", window, cx);
                }
                close
            })
            .unwrap_or(true)
        });
        if setup_open {
            this.setup_check(window, cx);
        }
        if !cfg!(test) {
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(700))
                        .await;
                    if this
                        .update_in(cx, |this, window, cx| this.check_watch(window, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        this
    }

    pub fn xf(&self) -> Xf {
        let (x, y, _, _) = self.canvas_bounds.get();
        Xf {
            ox: x,
            oy: y,
            pan_x: self.wb.pan.0,
            pan_y: self.wb.pan.1,
            k: self.wb.zoom,
        }
    }

    pub(crate) fn canvas_rect(&self) -> Bounds<Pixels> {
        let (x, y, w, h) = self.canvas_bounds.get();
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    pub fn close_popups(&mut self) {
        self.open_menu = None;
        self.ctx_menu = None;
        self.open_dropdown = None;
        self.color_pop = None;
    }

    pub fn any_popup(&self) -> bool {
        self.open_menu.is_some()
            || self.ctx_menu.is_some()
            || self.open_dropdown.is_some()
            || self.color_pop.is_some()
    }

    pub fn toast(
        &mut self,
        kind: ToastKind,
        msg: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.wb.toast(kind, msg);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(4500))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.wb.dismiss_toast(id);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
