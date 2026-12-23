//! Status bar.

use crate::app::*;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

impl OpenPlant {
    pub(crate) fn statusbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let doc = self.wb.doc();
        let zoom = if self.showing_render() {
            self.render_zoom
        } else {
            self.wb.zoom
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(10.))
            .py_1()
            .bg(c(PANEL))
            .border_t_1()
            .border_color(c(LINE))
            .child(
                div()
                    .text_color(c(MUTED))
                    .child(format!("{} - {} Diagram", doc.name, doc.kind)),
            )
            .child(div().flex_1())
            .child(
                icon_button("st-zoom-out")
                    .child("−")
                    .tooltip(|w, cx| Tooltip::new("Zoom out").build(w, cx))
                    .on_click(cx.listener(|this, _, w, cx| this.run("view.zoom-out", w, cx))),
            )
            .child(
                div()
                    .id("st-zoom")
                    .test_support()
                    .w(px(48.))
                    .text_center()
                    .cursor_pointer()
                    .hover(|s| s.text_color(c(BLUE)))
                    .child(format!("{}%", (zoom * 100.0).round()))
                    .tooltip(|w, cx| Tooltip::new("Fit the diagram").build(w, cx))
                    .on_click(cx.listener(|this, _, w, cx| this.run("view.fit", w, cx))),
            )
            .child(
                icon_button("st-zoom-in")
                    .child("+")
                    .tooltip(|w, cx| Tooltip::new("Zoom in").build(w, cx))
                    .on_click(cx.listener(|this, _, w, cx| this.run("view.zoom-in", w, cx))),
            )
            .into_any_element()
    }
}
