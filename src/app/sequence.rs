//! Pointer and commands on a sequence diagram: every edit goes into its
//! PlantUML text (`plantuml::sequence`), and PlantUML draws it again.

use super::*;
use crate::model::toolbox::{SeqTool, seq_tool};
use crate::plantuml::sequence::{Edit, Item, Kind, Sequence};
use gpui_kit::*;

/// What a press on the picture takes hold of.
#[derive(Clone, PartialEq)]
pub enum Grab {
    /// A participant's head: drag sideways to reorder.
    Head(String),
    /// A lifeline: drag to another one for a message.
    Lifeline(String),
    /// A message or note: drag up or down.
    Event(usize),
    /// Anything else, or a toolbox tool at work.
    Blank,
}

pub struct SeqDrag {
    pub grab: Grab,
    /// Where it started, in diagram units, and whether it left that spot.
    pub from: (f32, f32),
    pub moved: bool,
}

impl OpenPlant {
    /// The sequence diagram on screen; `None` while PlantUML still has to
    /// draw the latest edit.
    pub(crate) fn seq(&self) -> Option<&Sequence> {
        let live = self.live.as_ref()?;
        let seq = live.seq.as_ref()?;
        let shown = live.diagram == self.wb.project.active_diagram_id
            && self.wb.doc().source.as_ref() == Some(&seq.text);
        shown.then_some(seq)
    }

    pub(crate) fn seq_selected(&self) -> Option<&Item> {
        let (diagram, line, key) = self.seq_sel.as_ref()?;
        let seq = self.seq().filter(|_| *diagram == self.wb.project.active_diagram_id)?;
        seq.item(*line, key)
    }

    fn seq_select(&mut self, line: usize, key: String) {
        self.seq_sel = Some((self.wb.project.active_diagram_id.clone(), line, key));
    }

    /// Diagram to window, for the PlantUML render of a text diagram.
    pub(crate) fn render_xf(&self) -> Option<Xf> {
        let (_, (sw, sh)) = self.live.as_ref()?.full.as_ref()?;
        let (x, y, bw, bh) = self.render_bounds.get();
        // Fitted and centred at zoom 1, then panned.
        let fit = (bw / sw).min(bh / sh);
        Some(Xf {
            ox: x + (bw - sw * fit) / 2.0,
            oy: y + (bh - sh * fit) / 2.0,
            pan_x: self.render_pan.0,
            pan_y: self.render_pan.1,
            k: fit * self.render_zoom,
        })
    }

    pub(crate) fn seq_mouse(&self) -> Option<(f32, f32)> {
        Some(self.render_xf()?.world(self.mouse.0, self.mouse.1))
    }

    /// What is under (x, y), lifelines first: a message ends on them.
    pub(crate) fn seq_grab(&self, x: f32, y: f32) -> Grab {
        let Some(seq) = self.seq() else { return Grab::Blank };
        if let Some(p) = seq.nearest(x) {
            let top = p.rects[0][1] + p.rects[0][3];
            let bottom = p.rects.last().map_or(top, |r| r[1]);
            if (p.at - x).abs() <= 6.0 && y > top && y < bottom {
                return Grab::Lifeline(p.key.clone());
            }
        }
        match seq.hit(x, y) {
            Some(i) if i.kind == Kind::Participant => Grab::Head(i.key.clone()),
            Some(i) if matches!(i.kind, Kind::Message(..) | Kind::Note) => Grab::Event(i.line),
            _ => Grab::Blank,
        }
    }

    pub fn seq_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.canvas_focus, cx);
        window.prevent_default(); // as on the canvas: focus stays with an editor opened here
        if self.editing.is_some() {
            self.commit_edit(window, cx);
        }
        self.mouse = (f32::from(ev.position.x), f32::from(ev.position.y));
        let Some((x, y)) = self.seq_mouse() else { return };
        if ev.click_count >= 2 && self.wb.active_tool == "Select" {
            self.seq_drag = None;
            self.seq_click(x, y);
            return self.seq_edit(window, cx);
        }
        let grab = if self.wb.active_tool == "Select" {
            self.seq_grab(x, y)
        } else {
            Grab::Blank
        };
        self.seq_drag = Some(SeqDrag {
            grab,
            from: (x, y),
            moved: false,
        });
        cx.notify();
    }

    pub fn seq_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let before = self.seq_mouse().map(|(x, y)| self.seq_grab(x, y));
        self.mouse = (f32::from(ev.position.x), f32::from(ev.position.y));
        let Some((x, y)) = self.seq_mouse() else { return };
        if let Some(d) = &mut self.seq_drag {
            d.moved |= (x - d.from.0).abs() + (y - d.from.1).abs() > 5.0;
        }
        let live = self.seq_drag.is_some() || self.pending_from.is_some();
        if live || before != Some(self.seq_grab(x, y)) {
            cx.notify();
        }
    }

    pub fn seq_up(&mut self, ev: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.seq_drag.take() else { return };
        self.mouse = (f32::from(ev.position.x), f32::from(ev.position.y));
        cx.notify();
        let Some((x, y)) = self.seq_mouse() else { return };
        if self.wb.active_tool != "Select" {
            return self.seq_use(d, (x, y), ev.modifiers.shift, window, cx);
        }
        if !d.moved {
            return self.seq_click(x, y);
        }
        let Some(seq) = self.seq() else { return };
        let edit = match &d.grab {
            Grab::Head(key) => seq.move_participant(key, x),
            Grab::Event(line) => seq.move_event(*line, y),
            Grab::Lifeline(from) => match seq.nearest(x) {
                Some(to) => seq.add_message(from, &to.key, "->", y),
                None => return,
            },
            Grab::Blank => return,
        };
        self.seq_apply(edit, window, cx);
    }

    fn seq_click(&mut self, x: f32, y: f32) {
        let hit = self.seq().and_then(|s| s.hit(x, y));
        match hit.map(|i| (i.line, i.key.clone())) {
            Some((line, key)) => self.seq_select(line, key),
            None => self.seq_sel = None,
        }
    }

    /// The picked tool, from where the press started to where it ended.
    fn seq_use(
        &mut self,
        d: SeqDrag,
        (x, y): (f32, f32),
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(seq), Some(tool)) = (self.seq(), seq_tool(&self.wb.active_tool)) else {
            return;
        };
        let edit = match tool {
            SeqTool::Participant(kw) => seq.add_participant(kw, x),
            SeqTool::Fragment(kw) => seq.wrap(kw, d.from.1, y),
            SeqTool::Note => match (self.seq_grab(x, y), seq.hit(x, y)) {
                (Grab::Event(line), _) => seq.add_note(line, ""),
                (_, Some(i)) => seq.add_note(i.line, &i.key),
                (Grab::Lifeline(key), None) => {
                    let line = seq.participant(&key).map_or(0, |p| p.line);
                    seq.add_note(line, &key)
                }
                _ => Err("Click a message or a participant to pin the note to."),
            },
            SeqTool::Message(arrow) => {
                let near = |x: f32| seq.nearest(x).map(|p| p.key.clone());
                let from = if d.moved { near(d.from.0) } else { self.pending_from.clone() };
                let Some(from) = from else {
                    self.pending_from = near(x);
                    return;
                };
                // Clicking the names themselves means "at the end".
                let on_head = seq.hit(x, y).is_some_and(|i| i.kind == Kind::Participant);
                let y = if on_head { f32::MAX } else { y };
                seq.add_message(&from, &near(x).unwrap_or_default(), arrow, y)
            }
        };
        if edit.is_ok() && !keep {
            self.wb.active_tool = "Select".into();
        }
        self.pending_from = None;
        self.seq_apply(edit, window, cx);
    }

    pub(crate) fn seq_drop(&mut self, tool: &str, window: &mut Window, cx: &mut Context<Self>) {
        let pos = window.mouse_position();
        self.mouse = (f32::from(pos.x), f32::from(pos.y));
        self.wb.active_tool = tool.to_string();
        self.pending_from = None;
        if let Some(from) = self.seq_mouse() {
            let d = SeqDrag {
                grab: Grab::Blank,
                from,
                moved: false,
            };
            self.seq_use(d, from, false, window, cx);
        }
        window.focus(&self.canvas_focus, cx);
        cx.notify();
    }

    fn seq_apply(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        match edit {
            Ok((text, line)) => {
                self.seq_write(text);
                self.seq_select(line, String::new());
            }
            Err(why) => self.toast(ToastKind::Info, why, window, cx),
        }
        cx.notify();
    }

    fn seq_write(&mut self, text: String) {
        if self.wb.doc().source.as_ref() != Some(&text) {
            self.wb.set_source(text);
            self.live_now = true;
        }
    }

    pub fn seq_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.seq_selected().and_then(|i| Some(self.seq()?.delete(i))) else {
            return;
        };
        match edit {
            Ok(text) => {
                self.seq_sel = None;
                self.seq_write(text);
            }
            Err(why) => self.toast(ToastKind::Info, why, window, cx),
        }
        cx.notify();
    }

    pub fn seq_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.seq_selected() {
            let target = EditTarget::Sequence(i.line, i.key.clone());
            self.begin_edit(target, window, cx);
        }
    }

    pub(crate) fn seq_set_label(
        &mut self,
        (line, key): (usize, &str),
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edit = self
            .seq()
            .and_then(|s| Some(s.set_label(s.item(line, key)?, label)));
        if let Some(edit) = edit {
            self.seq_apply(edit, window, cx);
        }
    }
}
