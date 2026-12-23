//! Text diagrams: PlantUML's whole render with zoom and pan. A sequence
//! diagram is edited right on it (`app/sequence.rs`).

use crate::app::sequence::Grab;
use crate::app::*;
use crate::canvas::*;
use crate::model::toolbox::{SeqTool, seq_tool};
use crate::plantuml::sequence::Kind;
use crate::theme::*;
use crate::ui::{button, button_sm};
use gpui_kit::prelude::*;
use gpui_kit::*;

/// What is drawn over the picture, in diagram units.
#[derive(Default)]
struct Marks {
    /// x, y, w, h and whether it is selected (else hovered).
    boxes: Vec<([f32; 4], bool)>,
    /// From, to, arrow head at the end.
    lines: Vec<((f32, f32), (f32, f32), bool)>,
    band: Option<[f32; 4]>,
}

impl OpenPlant {
    /// Text diagrams (sequence, activity, ...) have no canvas: they are
    /// their PlantUML render.
    pub(crate) fn showing_render(&self) -> bool {
        self.wb.doc().source.is_some()
    }

    fn marks(&self) -> Marks {
        let mut m = Marks::default();
        let (Some(seq), Some((x, y))) = (self.seq(), self.seq_mouse()) else {
            return m;
        };
        if let Some(i) = self.seq_selected() {
            m.boxes.extend(i.rects.iter().map(|r| (*r, true)));
        }
        let (Some((_, (sw, sh))), tool) = (
            self.live.as_ref().and_then(|l| l.full.as_ref()),
            seq_tool(&self.wb.active_tool),
        ) else {
            return m;
        };
        let drag = self.seq_drag.as_ref().filter(|d| d.moved);
        let message = |m: &mut Marks, from: &str| {
            if let (Some(a), Some(b)) = (seq.participant(from), seq.nearest(x)) {
                m.lines.push(((a.at, y), (x, y), true));
                m.boxes.extend(b.rects.iter().map(|r| (*r, false)));
            }
        };
        match (drag.map(|d| (&d.grab, d.from)), tool) {
            (Some((Grab::Head(_), _)), _) => m.lines.push(((x, 0.0), (x, *sh), false)),
            (Some((Grab::Event(_), _)), _) => m.lines.push(((0.0, y), (*sw, y), false)),
            (Some((Grab::Lifeline(from), _)), _) => message(&mut m, from),
            (Some((_, (_, y0))), Some(SeqTool::Fragment(_))) => {
                m.band = Some([0.0, y.min(y0), *sw, (y - y0).abs()]);
            }
            (Some((_, (x0, _))), Some(SeqTool::Message(_))) => {
                if let Some(from) = seq.nearest(x0) {
                    message(&mut m, &from.key);
                }
            }
            (None, Some(SeqTool::Message(_))) => match &self.pending_from {
                Some(from) => message(&mut m, from),
                None => {
                    let near = seq.nearest(x).into_iter();
                    m.boxes.extend(near.flat_map(|p| &p.rects).map(|r| (*r, false)));
                }
            },
            (None, Some(SeqTool::Participant(_))) => {
                m.lines.push(((x, 0.0), (x, *sh), false));
            }
            (None, _) if self.seq_drag.is_none() => {
                let hit = seq.hit(x, y).into_iter();
                m.boxes.extend(hit.flat_map(|i| &i.rects).map(|r| (*r, false)));
            }
            _ => {}
        }
        m
    }

    pub(crate) fn render_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let id = &self.wb.project.active_diagram_id;
        let live = self.live.as_ref().filter(|l| &l.diagram == id && l.full.is_some());
        let message = |t: &'static str| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(c(MUTED))
                .child(t)
        };
        let body = match (live, &self.live_err) {
            (Some(live), _) => {
                let image = live.images.get("").cloned();
                let (sw, sh) = live.full.as_ref().map_or((0.0, 0.0), |f| f.1);
                let cell = self.render_bounds.clone();
                let (entity, marks) = (cx.entity(), self.marks());
                canvas(
                    move |b, window, _| {
                        let now = (
                            f32::from(b.origin.x),
                            f32::from(b.origin.y),
                            f32::from(b.size.width),
                            f32::from(b.size.height),
                        );
                        if cell.replace(now) != now {
                            window.request_animation_frame();
                        }
                    },
                    move |_, _, window, cx| {
                        if let Some(xf) = entity.read(cx).render_xf() {
                            let at = xf.p(0.0, 0.0);
                            let ib = Bounds::new(at, size(px(sw * xf.k), px(sh * xf.k)));
                            if let Some(image) = image {
                                let _ = window.paint_image(ib, ib, Corners::default(), image, 0, false);
                            }
                            paint_marks(&marks, &xf, window);
                        }
                        // Window-wide, so drags live on outside the picture.
                        let e = entity.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble {
                                e.update(cx, |this, cx| match this.drag {
                                    Drag::None => this.seq_move(ev, cx),
                                    _ => this.root_move(ev, window, cx),
                                });
                            }
                        });
                        let e = entity.clone();
                        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble {
                                e.update(cx, |this, cx| match this.drag {
                                    Drag::None => this.seq_up(ev, window, cx),
                                    _ => this.root_up(ev, window, cx),
                                });
                            }
                        });
                    },
                )
                .absolute()
                .top(px(48.))
                .left(px(24.))
                .right(px(24.))
                .bottom(px(24.))
                .into_any_element()
            }
            (None, Some(e)) if renderer_missing(e) => div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .text_color(c(MUTED))
                .child("Diagrams are rendered by PlantUML (Java + plantuml.jar).")
                .child(button("render-setup", "Set up PlantUML").on_click(cx.listener(
                    |this, _, w, cx| {
                        this.setup_open = true;
                        this.setup_check(w, cx);
                        cx.notify();
                    },
                )))
                .into_any_element(),
            (None, Some(_)) => message("").into_any_element(),
            (None, None) => message("Rendering with PlantUML…").into_any_element(),
        };
        let cursor = match self.seq_mouse().map(|(x, y)| self.seq_grab(x, y)) {
            _ if self.wb.active_tool != "Select" => CursorStyle::Crosshair,
            Some(Grab::Lifeline(_)) => CursorStyle::Crosshair,
            Some(Grab::Head(_) | Grab::Event(_)) => CursorStyle::OpenHand,
            _ => CursorStyle::Arrow,
        };
        let editor = self.editing.as_ref().and_then(|ed| {
            let EditTarget::Sequence(line, key) = &ed.target else {
                return None;
            };
            let r = self.seq()?.item(*line, key)?.rects[0];
            let xf = self.render_xf()?;
            let w = (r[2] * xf.k).max(200.0);
            let x = xf.sx(r[0] + r[2] / 2.0) - w / 2.0;
            Some(self.label_editor(&ed.input, self.in_view((x, xf.sy(r[1]))), w, cx))
        });
        div()
            .id("render-view")
            .test_support()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(c(0xffffff))
            .key_context(crate::commands::CANVAS)
            .track_focus(&self.canvas_focus)
            .cursor(cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev, w, cx| this.seq_down(ev, w, cx)),
            )
            .on_scroll_wheel(cx.listener(|this, ev, _, cx| this.render_wheel(ev, cx)))
            .on_drop(cx.listener(|this, d: &ToolDrag, w, cx| {
                let tool = d.0.clone();
                this.seq_drop(&tool, w, cx);
            }))
            .child(body)
            .children(self.seq_hint().map(|h| self.hint_pill(h, cx)))
            .children(self.seq_bar(cx))
            .children(editor)
            .children(self.render_error())
            .into_any_element()
    }

    /// Window position -> position inside the render view (its picture
    /// starts 24, 48 in).
    fn in_view(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (ox, oy, _, _) = self.render_bounds.get();
        (x - ox + 24.0, y - oy + 48.0)
    }

    fn seq_hint(&self) -> Option<String> {
        let drawn = self.live.as_ref().is_some_and(|l| l.seq.is_some());
        if self.seq().is_none() {
            // The picture is behind the text; it can't be edited yet.
            return (drawn && self.live_err.is_none()).then(|| "Updating the picture…".into());
        }
        let tool = &self.wb.active_tool;
        Some(match seq_tool(tool) {
            Some(SeqTool::Participant(_)) => format!("{tool}: click where it goes"),
            Some(SeqTool::Message(_)) if self.pending_from.is_some() => {
                format!("{tool}: now click who receives it, at the height it goes")
            }
            Some(SeqTool::Message(_)) => format!("{tool}: click who sends it"),
            Some(SeqTool::Fragment(_)) => format!("{tool}: click a message, or drag over several"),
            Some(SeqTool::Note) => format!("{tool}: click a message or a participant"),
            None => {
                let (x, y) = self.seq_mouse()?;
                match self.seq_grab(x, y) {
                    Grab::Lifeline(_) => "Drag to another lifeline to add a message".into(),
                    _ => return None,
                }
            }
        })
    }

    fn seq_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.editing.is_some() || self.seq_drag.is_some() || self.wb.active_tool != "Select" {
            return None;
        }
        let i = self.seq_selected()?;
        let (r, xf) = (i.rects[0], self.render_xf()?);
        const H: f32 = 36.0;
        let (x, y) = self.in_view((xf.sx(r[0] + r[2] / 2.0), xf.sy(r[1])));
        // Under it when there is no room above.
        let below = y + r[3] * xf.k + 10.0;
        let top = if y - H - 10.0 >= 4.0 { y - H - 10.0 } else { below };
        let edit = if i.kind == Kind::Participant { "Rename" } else { "Edit text" };
        Some(
            crate::ui::popup_panel()
                .id("seq-bar")
                .test_support()
                .absolute()
                .left(px((x - 75.0).max(4.0)))
                .top(px(top))
                .h(px(H))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(6.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    button_sm("seq-edit", edit)
                        .on_click(cx.listener(|this, _, w, cx| this.seq_edit(w, cx))),
                )
                .child(
                    button_sm("seq-del", "Delete")
                        .on_click(cx.listener(|this, _, w, cx| this.seq_delete(w, cx))),
                )
                .into_any_element(),
        )
    }

    /// PlantUML's error, over the last good render (both views).
    pub(crate) fn render_error(&self) -> Option<impl IntoElement> {
        let e = self.live_err.clone().filter(|e| !renderer_missing(e))?;
        Some(
            div()
                .id("render-error")
                .test_support()
                .absolute()
                .left(px(12.))
                .right(px(12.))
                .bottom(px(12.))
                .px_4()
                .py_2()
                .rounded(px(6.))
                .bg(ca(PANEL, 0.95))
                .border_1()
                .border_color(c(RED))
                .text_xs()
                .text_color(c(RED))
                .font_family(MONO_FONT)
                .child(format!("PlantUML: {e}")),
        )
    }
}

fn paint_marks(m: &Marks, xf: &Xf, window: &mut Window) {
    const PAD: f32 = 4.0;
    for (r, selected) in &m.boxes {
        let b = Bounds::new(
            xf.p(r[0] - PAD, r[1] - PAD),
            size(px((r[2] + 2.0 * PAD) * xf.k), px((r[3] + 2.0 * PAD) * xf.k)),
        );
        let (w, color) = if *selected { (2.0, c(BLUE)) } else { (1.0, ca(BLUE, 0.6)) };
        window.paint_quad(quad(b, px(3.), transparent_black(), px(w), color, BorderStyle::Solid));
    }
    if let Some(r) = m.band {
        let b = Bounds::new(xf.p(r[0], r[1]), size(px(r[2] * xf.k), px(r[3] * xf.k)));
        window.paint_quad(fill(b, ca(BLUE, 0.15)));
    }
    for (a, b, head) in &m.lines {
        let (a, b) = (xf.p(a.0, a.1), xf.p(b.0, b.1));
        stroke_path(window, &[a, b], 2.0, c(BLUE), None, false);
        if *head {
            let back = if b.x >= a.x { px(-10.) } else { px(10.) };
            let tip = [b, point(b.x + back, b.y - px(5.)), point(b.x + back, b.y + px(5.))];
            fill_path(window, &tip, c(BLUE));
        }
    }
}

fn renderer_missing(e: &str) -> bool {
    e.starts_with("PlantUML is not installed") || e.starts_with("Java not found")
}
