//! Working diagrams, toolbox and panel resizers.

use crate::app::*;
use crate::model::toolbox::{DIAGRAM_KINDS, SEQUENCE_GROUPS, TOOL_GROUPS, ToolKind};
use crate::theme::*;
use crate::ui::icons::*;
use crate::ui::*;
use crate::workbench::ToastKind;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::*;

impl OpenPlant {
    pub(crate) fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let groups = self.toolbox(cx);
        let diagrams = self.wb.diagrams_sorted();
        let active = self.wb.project.active_diagram_id.clone();
        let many = diagrams.len() > 1;
        let rows = diagrams.into_iter().map(|(id, name)| {
            let is_active = id == active;
            let kind = self
                .wb
                .project
                .diagrams
                .get(&id)
                .map(|d| d.kind.clone())
                .unwrap_or_default();
            let (a, b) = (id.clone(), id.clone());
            div()
                .id(eid(format!("wd-{id}")))
                .test_support()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(c(HOVER)))
                .when(is_active, |d| d.bg(sel_bg()))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.wb.activate_diagram(&a);
                    this.wb.selected_node = Some(a.clone());
                    this.pending_fit = true;
                    this.focus_canvas(w, cx);
                    cx.notify();
                }))
                .child(diagram_doc_icon())
                .child(
                    div()
                        .truncate()
                        .when(is_active, |d| d.text_color(c(BLUE)))
                        .child(name.replace('\n', " ")),
                )
                .child(div().text_color(c(MUTED)).truncate().child(kind))
                .when(many, |d| {
                    d.child(div().flex_1()).child(
                        div()
                            .id(eid(format!("wdx-{b}")))
                            .test_support()
                            .px_1()
                            .rounded(px(6.))
                            .text_color(c(MUTED))
                            .hover(|s| s.bg(c(HOVER)).text_color(c(RED)))
                            .child("×")
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.wb.delete_diagram(&b);
                                this.toast(
                                    ToastKind::Info,
                                    "Diagram deleted. Ctrl+Z to undo.",
                                    w,
                                    cx,
                                );
                            })),
                    )
                })
        });
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.wb.sidebar_w))
            .h_full()
            .bg(c(PANEL))
            .child(
                div()
                    .flex()
                    .items_center()
                    .pr_2()
                    .child(header("WORKING DIAGRAMS").flex_1())
                    .child(
                        icon_button("wd-new")
                            .child(div().text_color(c(FG)).child("+"))
                            .tooltip(|w, cx| Tooltip::new("New diagram").build(w, cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_dropdown = Some("new-diagram");
                                cx.notify();
                            })),
                    ),
            )
            .children((self.open_dropdown == Some("new-diagram")).then(|| {
                deferred(
                    anchored().snap_to_window().child(
                        div()
                            .id("wd-kinds")
                            .test_support()
                            .ml(px(self.wb.sidebar_w - 200.0))
                            .w(px(190.))
                            .p_1()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c(LINE))
                            .bg(c(RAISED))
                            .occlude()
                            .children(DIAGRAM_KINDS.iter().enumerate().map(|(i, k)| {
                                let k = *k;
                                div()
                                    .id(("wd-kind", i))
                                    .test_support()
                                    .px(px(10.))
                                    .py(px(6.))
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(HOVER)))
                                    .child(k)
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.open_dropdown = None;
                                        this.wb.add_diagram(k.trim_end_matches(" Diagram"));
                                        this.pending_fit = true;
                                        this.focus_canvas(w, cx);
                                        cx.notify();
                                    }))
                            })),
                    ),
                )
                .with_priority(3)
            }))
            .child(
                div()
                    .id("working")
                    .test_support()
                    .flex_none()
                    .max_h(px(170.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(header("TOOLBOX").mt(px(10.)))
            .child(div().px_3().pb(px(6.)).child(field(&self.tool_search)))
            .child(groups)
            .child(self.resizer(true, cx))
            .into_any_element()
    }

    /// Select, then the element groups; a search shows matches from all of
    /// them at once.
    fn toolbox(&self, cx: &mut Context<Self>) -> Btn {
        let query = self.tool_search.read(cx).value().trim().to_lowercase();
        let row = |id: ElementId, on: bool, icon: AnyElement, label: &'static str| {
            div()
                .id(id)
                .test_support()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(c(HOVER)))
                .when(on, |d| d.bg(sel_bg()))
                .child(div().w(px(22.)).flex().justify_center().child(icon))
                .child(div().flex_1().truncate().child(label))
        };
        let pick = |label: &'static str| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, w, cx| {
                this.wb.active_tool = label.to_string();
                this.pending_from = None;
                this.focus_canvas(w, cx);
                cx.notify();
            })
        };
        let tool = self.wb.active_tool.as_str();
        let mut groups = div()
            .id("toolbox")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                row(
                    eid("tool-select"),
                    tool == "Select",
                    cursor_arrow().into_any_element(),
                    "Select",
                )
                .on_click(pick("Select")),
            );
        let doc = self.wb.doc();
        let sets = match (&doc.source, doc.kind.as_str()) {
            (None, _) => TOOL_GROUPS,
            (Some(_), "Sequence") => SEQUENCE_GROUPS,
            // Kept as text: nothing here could be placed on it.
            (Some(_), _) => {
                return groups.child(
                    div()
                        .id("toolbox-text")
                        .test_support()
                        .px_3()
                        .py_2()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap_2()
                        .text_color(c(MUTED))
                        .child("This diagram is edited as PlantUML text.")
                        .child(button_sm("toolbox-puml", "Open the text").on_click(
                            cx.listener(|this, _, w, cx| this.open_tab("puml", w, cx)),
                        )),
                );
            }
        };
        let mut shown = vec![];
        for (i, g) in sets.iter().enumerate() {
            let open = self.wb.open_groups.get(i).copied().unwrap_or(false);
            if query.is_empty() {
                groups = groups.child(
                    div()
                        .id(("grp", i))
                        .test_support()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py(px(5.))
                        .cursor_pointer()
                        .hover(|s| s.bg(c(HOVER)))
                        .child(div().flex_1().truncate().child(g.name))
                        .child(chevron(if open { "up" } else { "down" }, c(MUTED)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(v) = this.wb.open_groups.get_mut(i) {
                                *v = !*v;
                            }
                            cx.notify();
                        })),
                );
            }
            for (j, t) in g.tools.iter().enumerate() {
                let label = t.label;
                let show = if query.is_empty() {
                    open
                } else {
                    // Relations repeat across groups; one hit is enough.
                    label.to_lowercase().contains(&query) && !shown.contains(&label)
                };
                if !show {
                    continue;
                }
                shown.push(label);
                let edge = t.kind == ToolKind::Edge;
                groups = groups.child(
                    row(
                        eid(format!("tool-{i}-{j}")),
                        tool == label,
                        tool_icon(label, edge).into_any_element(),
                        label,
                    )
                    .tooltip(move |w, cx| {
                        Tooltip::new(if edge && std::ptr::eq(sets, SEQUENCE_GROUPS) {
                            "Click, then click the sender and the receiver"
                        } else if edge {
                            "Click, then click 2 shapes, or drag onto the canvas"
                        } else {
                            "Click, then click the canvas, or drag onto it"
                        })
                        .build(w, cx)
                    })
                    .on_drag(ToolDrag(label.to_string()), |d, _, _, cx| {
                        cx.new(|_| DragGhost(d.0.clone()))
                    })
                    .on_click(pick(label)),
                );
            }
        }
        groups.when(!query.is_empty() && shown.is_empty(), |d| {
            d.child(
                div()
                    .px_3()
                    .py_2()
                    .text_color(c(MUTED))
                    .child("No element has that name."),
            )
        })
    }

    pub(crate) fn resizer(&self, left: bool, cx: &mut Context<Self>) -> Btn {
        div()
            .id(if left { "resize-left" } else { "resize-right" })
            .test_support()
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(7.))
            .when(left, |d| d.right(px(-3.)))
            .when(!left, |d| d.left(px(-3.)))
            .cursor(CursorStyle::ResizeLeftRight)
            .hover(|s| s.bg(ca(BLUE, 0.35)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if ev.click_count >= 2 {
                        if left {
                            this.wb.sidebar_w = 264.0;
                        } else {
                            this.wb.navigator_w = 300.0;
                        }
                        this.settings.sidebar_w = this.wb.sidebar_w;
                        this.settings.navigator_w = this.wb.navigator_w;
                        this.settings.save();
                    } else {
                        let w0 = if left {
                            this.wb.sidebar_w
                        } else {
                            this.wb.navigator_w
                        };
                        this.drag = Drag::Splitter {
                            left,
                            sx: f32::from(ev.position.x),
                            w0,
                        };
                    }
                    cx.notify();
                }),
            )
    }
}
