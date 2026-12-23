//! Canvas element: painter, input wiring, tool hint, label editor.

use crate::app::*;
use crate::canvas::*;
use crate::commands::*;
use crate::model::*;
use crate::theme::*;
use gpui_kit::component::input::Input;
use crate::ui::{button, button_sm};
use gpui_kit::prelude::*;
use gpui_kit::*;

impl OpenPlant {
    /// Text diagrams (sequence, activity, ...) have no canvas: they are
    /// their PlantUML render, with zoom and pan.
    pub(crate) fn showing_render(&self) -> bool {
        self.wb.doc().source.is_some()
    }

    /// The whole PlantUML render of a text diagram, rasterised for the
    /// current zoom (`app/raster.rs`), so it stays sharp.
    fn render_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let id = &self.wb.project.active_diagram_id;
        let full = self.live.as_ref().filter(|l| &l.diagram == id).and_then(|l| {
            Some((l.images.get("")?.clone(), l.full.as_ref()?.1))
        });
        let message = |t: &'static str| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(c(MUTED))
                .child(t)
        };
        let body = match (full, &self.live_err) {
            (Some((image, (sw, sh))), _) => {
                let cell = self.render_bounds.clone();
                let (z, (panx, pany)) = (self.render_zoom, self.render_pan);
                canvas(
                    move |b, _, _| {
                        cell.set((
                            f32::from(b.origin.x),
                            f32::from(b.origin.y),
                            f32::from(b.size.width),
                            f32::from(b.size.height),
                        ))
                    },
                    move |b, _, window, _| {
                        let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
                        let k = (bw / sw).min(bh / sh) * z;
                        // Fitted and centred at zoom 1, then panned.
                        let (w, h) = (sw * k, sh * k);
                        let x = f32::from(b.origin.x) + (bw - sw * k / z) / 2.0 + panx;
                        let y = f32::from(b.origin.y) + (bh - sh * k / z) / 2.0 + pany;
                        let ib = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
                        let _ = window.paint_image(b, ib, Corners::default(), image.clone(), 0, false);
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
        div()
            .id("render-view")
            .test_support()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(c(0xffffff))
            .on_scroll_wheel(cx.listener(|this, ev, _, cx| this.render_wheel(ev, cx)))
            .child(body)
            .children(self.render_error())
            .into_any_element()
    }

    /// PlantUML's error, over the last good render (both views).
    fn render_error(&self) -> Option<impl IntoElement> {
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

    pub(crate) fn canvas_view(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.showing_render() {
            return self.render_view(cx);
        }
        let doc = self.wb.doc().clone();
        let idle = matches!(self.drag, Drag::None);
        let ov = Overlay {
            selected: self.wb.selected_shapes.clone(),
            selected_rel: self.wb.selected_relations.clone(),
            hover: self.hover.clone(),
            pending_from: self.pending_from.clone(),
            rubber: match &self.drag {
                Drag::Rubber { sx, sy, cx, cy, .. } if (cx - sx).abs() + (cy - sy).abs() > 3.0 => {
                    Some((*sx, *sy, *cx, *cy))
                }
                _ => None,
            },
            connect: match &self.drag {
                Drag::Connect {
                    from,
                    cx,
                    cy,
                    target,
                } => Some((from.clone(), *cx, *cy, target.clone())),
                _ => match &self.ctx_menu {
                    Some(m) if m.connect_from.is_some() => {
                        m.connect_from.clone().map(|f| (f, m.x, m.y, None))
                    }
                    _ => self.pending_from.clone().map(|f| {
                        let t = self.hover.clone().filter(|h| *h != f);
                        (f, self.mouse.0, self.mouse.1, t)
                    }),
                },
            },
            show_arrows: idle && self.wb.active_tool == "Select" && self.editing.is_none(),
            grid: self.wb.show_grid,
            minimap: self.wb.show_minimap && self.wb.ext_on("thumbs"),
            sprites: self.sprites(),
            editing: self.editing.as_ref().map(|e| match &e.target {
                EditTarget::Shape(id) | EditTarget::Relation(id) => id.clone(),
                // The class stays drawn while a member is typed below it.
                EditTarget::NewMember(..) => String::new(),
            }),
        };
        let (pan, k) = (self.wb.pan, self.wb.zoom);
        let cell = self.canvas_bounds.clone();
        let entity = cx.entity();
        let painter = canvas(
            move |b, window, _| {
                let now = (
                    f32::from(b.origin.x),
                    f32::from(b.origin.y),
                    f32::from(b.size.width),
                    f32::from(b.size.height),
                );
                // A resized canvas re-renders once so view state (auto-fit,
                // hit testing) sees the new bounds.
                if cell.replace(now) != now {
                    window.request_animation_frame();
                }
            },
            move |b, _, window, cx| {
                let xf = Xf {
                    ox: f32::from(b.origin.x),
                    oy: f32::from(b.origin.y),
                    pan_x: pan.0,
                    pan_y: pan.1,
                    k,
                };
                window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
                    paint_canvas(&doc, &xf, b, &ov, window, cx)
                });
                // Window-wide listeners keep drags alive outside the canvas.
                let e = entity.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        e.update(cx, |this, cx| this.root_move(ev, window, cx));
                    }
                });
                let e = entity.clone();
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        e.update(cx, |this, cx| this.root_up(ev, window, cx));
                    }
                });
            },
        )
        .size_full();

        let tool = self.wb.active_tool.clone();
        let over_arrow = idle && self.cursor == CursorStyle::PointingHand;
        let hint = (tool != "Select" || over_arrow).then(|| {
            let text = if over_arrow {
                "Click to add a connected element, or drag to an existing one.".to_string()
            } else if crate::model::toolbox::is_edge_tool(&tool) {
                if self.pending_from.is_some() {
                    format!("{tool}: now click the element to connect to")
                } else {
                    format!("{tool}: click the element to start from")
                }
            } else {
                format!("{tool}: click where you want it")
            };
            div()
                .absolute()
                .top(px(12.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("tool-hint")
                        .test_support()
                        .flex()
                        .items_center()
                        .gap_2()
                        .rounded_full()
                        .border_1()
                        .border_color(c(CHIP))
                        .bg(ca(PANEL, 0.9))
                        .px_4()
                        .py(px(6.))
                        .text_xs()
                        .text_color(c(PAPER))
                        .shadow_lg()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(text)
                        .children((!over_arrow).then(|| {
                            div()
                                .id("tool-hint-x")
                                .test_support()
                                .px_1()
                                .cursor_pointer()
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(YELLOW))
                                .child("✕")
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.pending_from = None;
                                    this.wb.active_tool = "Select".into();
                                    this.focus_canvas(w, cx);
                                    cx.notify();
                                }))
                        })),
                )
        });
        let editor = self.editing.as_ref().and_then(|ed| {
            let xf = self.xf();
            let (cx0, cy0, _, _) = self.canvas_bounds.get();
            let doc = self.wb.doc();
            let (x, y, w) = match &ed.target {
                EditTarget::Shape(id) => {
                    let s = doc.shape(id)?;
                    let top = match s.kind() {
                        ShapeKind::Class | ShapeKind::Interface | ShapeKind::Component => s.y + 2.0,
                        ShapeKind::Package => s.y + 26.0,
                        ShapeKind::Actor => s.y + s.h - 40.0,
                        _ => s.y + s.h / 2.0 - 16.0 / xf.k,
                    };
                    (xf.sx(s.x), xf.sy(top), (s.w * xf.k).max(150.0))
                }
                EditTarget::NewMember(id, _) => {
                    let s = doc.shape(id)?;
                    (xf.sx(s.x), xf.sy(s.y + s.h) + 4.0, (s.w * xf.k).max(220.0))
                }
                EditTarget::Relation(id) => {
                    let r = doc.relations.iter().find(|r| &r.id == id)?;
                    let route = relation_route(doc, r)?;
                    (
                        xf.sx(route.label.0) - 80.0,
                        xf.sy(route.label.1) - 18.0,
                        160.0,
                    )
                }
            };
            Some(
                div()
                    .id("label-editor")
                    .test_support()
                    .absolute()
                    .left(px(x - cx0))
                    .top(px(y - cy0))
                    .w(px(w))
                    .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.editing = None;
                            this.focus_canvas(w, cx);
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        Input::new(&ed.input)
                            .bg(c(0xffffff))
                            .text_color(c(0x111111))
                            .border_color(c(BLUE)),
                    ),
            )
        });
        div()
            .id("diagram-wrap")
            .test_support()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(c(PAPER))
            .key_context(CANVAS)
            .track_focus(&self.canvas_focus)
            .cursor(self.cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev, w, cx| this.canvas_down(ev, w, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev, w, cx| this.canvas_down(ev, w, cx)),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, ev, w, cx| this.canvas_down(ev, w, cx)),
            )
            .on_scroll_wheel(cx.listener(|this, ev, w, cx| this.canvas_wheel(ev, w, cx)))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| {
                if ev.keystroke.key == "space"
                    && this.canvas_focus.is_focused(w)
                    && !this.space_down
                {
                    this.space_down = true;
                    this.cursor = CursorStyle::OpenHand;
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, ev: &KeyUpEvent, _, cx| {
                if ev.keystroke.key == "space" {
                    this.space_down = false;
                    this.cursor = CursorStyle::Arrow;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|this, d: &ToolDrag, w, cx| {
                let tool = d.0.clone();
                this.drop_tool(&tool, w, cx);
            }))
            .child(painter)
            .children(hint)
            .children(self.shape_bar(cx))
            .children(self.empty_start(cx))
            .children(editor)
            .children(self.render_error())
            .into_any_element()
    }
}

/// Actions on the selected shape, and the way in on an empty canvas.
impl OpenPlant {
    fn shape_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let quiet = matches!(self.drag, Drag::None)
            && self.wb.active_tool == "Select"
            && self.editing.is_none()
            && self.ctx_menu.is_none()
            && self.wb.selected_relations.is_empty();
        let [id] = self.wb.selected_shapes.as_slice() else {
            return None;
        };
        let s = self.wb.doc().shape(id).filter(|_| quiet)?;
        const H: f32 = 36.0;
        // Clear of the connect arrows; under the shape when there is no room.
        const GAP: f32 = 30.0;
        let is_class = matches!(s.kind(), ShapeKind::Class | ShapeKind::Interface);
        let width = if is_class { 340.0 } else { 160.0 };
        let xf = self.xf();
        let (cx0, cy0, cw, ch) = self.canvas_bounds.get();
        let above = xf.sy(s.y) - cy0 - GAP - H;
        let top = if above >= 4.0 {
            above
        } else {
            (xf.sy(s.y + s.h) - cy0 + GAP).min(ch - H - 4.0)
        };
        let left = (xf.sx(s.x + s.w / 2.0) - cx0 - width / 2.0).clamp(4.0, (cw - width).max(4.0));
        let fill = s.style.as_ref().and_then(|st| st.fill.clone());
        let fill = fill.as_deref().unwrap_or(DEFAULT_FILL);
        let swatch = self.swatch("bar-fill", fill, "Fill color", cx);
        let member = |bar_id: &'static str, label: &'static str, method: bool| {
            let id = id.clone();
            button_sm(bar_id, label).on_click(cx.listener(move |this, _, w, cx| {
                this.begin_edit(EditTarget::NewMember(id.clone(), method), w, cx);
            }))
        };
        Some(
            crate::ui::popup_panel()
                .id("shape-bar")
                .test_support()
                .absolute()
                .left(px(left))
                .top(px(top))
                .h(px(H))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(6.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(swatch)
                .when(is_class, |d| {
                    d.child(member("bar-attr", "+ Attribute", false))
                        .child(member("bar-method", "+ Method", true))
                })
                .child(
                    button_sm("bar-dup", "Duplicate")
                        .on_click(cx.listener(|this, _, w, cx| this.run("edit.duplicate", w, cx))),
                )
                .child(
                    button_sm("bar-del", "Delete")
                        .on_click(cx.listener(|this, _, w, cx| this.run("edit.delete", w, cx))),
                )
                .into_any_element(),
        )
    }

    fn empty_start(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::model::toolbox::*;
        let doc = self.wb.doc();
        if !doc.shapes.is_empty() || self.wb.active_tool != "Select" || self.ctx_menu.is_some() {
            return None;
        }
        let tool = TOOL_GROUPS[tool_group_for(&doc.kind)].tools[0].label;
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("empty-start")
                        .test_support()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .text_color(c(0x3b4448))
                        .child(
                            div()
                                .text_size(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("This diagram is empty"),
                        )
                        .child("Drag an element here from the toolbox, or start with one of these.")
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(button("start-add", format!("Add {tool}")).on_click(
                                    cx.listener(move |this, _, w, cx| {
                                        let (x, y, cw, ch) = this.canvas_bounds.get();
                                        let (wx, wy) =
                                            this.xf().world(x + cw / 2.0, y + ch / 2.0);
                                        let (sw, sh) = default_size(shape_kind(tool));
                                        let (x, y) = (wx - sw / 2.0, wy - sh / 2.0);
                                        let id = this.wb.add_shape(tool, x, y, None);
                                        this.begin_edit(EditTarget::Shape(id), w, cx);
                                    }),
                                ))
                                .child(button("start-open", "Open a file").on_click(
                                    cx.listener(|this, _, w, cx| this.run("file.open", w, cx)),
                                ))
                                .child(button("start-ai", "Draw with AI").on_click(
                                    cx.listener(|this, _, w, cx| this.open_tab("ai", w, cx)),
                                )),
                        ),
                )
                .into_any_element(),
        )
    }
}

fn renderer_missing(e: &str) -> bool {
    e.starts_with("PlantUML is not installed") || e.starts_with("Java not found")
}
