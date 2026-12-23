//! Menu bar and dropdown menus.

use crate::app::*;
use crate::commands::*;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::prelude::*;
use gpui_kit::*;

impl OpenPlant {
    /// Title bar: app mark, menus, document name, palette, then the
    /// native window buttons (drawn by gpui-kit's `TitleBar`).
    pub(crate) fn menubar(&self, cx: &mut Context<Self>) -> AnyElement {
        let doc_name = self
            .wb
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled".into());
        let mut bar = div()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(2.))
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pr_2()
                    .child(div().size(px(12.)).rounded(px(3.)).bg(c(BLUE)))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .child("OpenPlant"),
                    ),
            );
        for (i, m) in MENUS.iter().enumerate() {
            let open = self.open_menu == Some(i);
            let btn = div()
                .id(("menu", i))
                .test_support()
                .px_2()
                .py(px(3.))
                .border_1()
                .border_color(transparent_black())
                .line_height(px(16.))
                .rounded(px(6.))
                .text_xs()
                .cursor_pointer()
                .hover(|s| s.bg(c(HOVER)))
                .when(open, |d| d.bg(c(HOVER)))
                .child(m.label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ctx_menu = None;
                    this.open_menu = if this.open_menu == Some(i) {
                        None
                    } else {
                        Some(i)
                    };
                    cx.notify();
                }));
            let mut wrap = div().relative().child(btn);
            if open {
                wrap = wrap.child(
                    div().absolute().top(px(28.)).left_0().child(
                        deferred(anchored().snap_to_window().child(self.menu_panel(i, cx)))
                            .with_priority(2),
                    ),
                );
            }
            bar = bar.child(wrap);
        }
        let title = div()
            .flex_1()
            .flex()
            .justify_center()
            .gap(px(6.))
            .text_xs()
            .text_color(c(MUTED))
            .child(doc_name)
            .child(div().child("·"))
            .child(
                div()
                    .max_w(px(420.))
                    .truncate()
                    .child(self.wb.doc().name.replace('\n', " ")),
            )
            .when(self.wb.project.modified, |d| {
                d.child(div().text_color(c(BLUE)).child("●"))
            });
        let bar = bar
            .child(title)
            .child(
                div()
                    .id("palette-btn")
                    .test_support()
                    .px_2()
                    .py(px(3.))
                    .border_1()
                    .border_color(transparent_black())
                    .line_height(px(16.))
                    .rounded(px(6.))
                    .text_xs()
                    .cursor_pointer()
                    .hover(|s| s.bg(c(HOVER)))
                    .child("Palette")
                    .on_click(cx.listener(|this, _, w, cx| this.run("view.palette", w, cx))),
            )
            .child(div().w(px(8.)));
        gpui_kit::component::TitleBar::new()
            .bg(c(PANEL))
            .border_color(c(LINE))
            .pl(px(8.))
            .on_close_window(cx.listener(|this, _, w, cx| this.run("app.quit", w, cx)))
            .child(bar)
            .into_any_element()
    }

    pub(crate) fn menu_panel(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let mut panel = popup_panel().min_w(px(220.)).p(px(6.)).flex().flex_col();
        for (j, item) in MENUS[i].items.iter().enumerate() {
            let Some(cmd_id) = item.cmd else {
                panel = panel.child(sep());
                continue;
            };
            let off = match cmd_id {
                "edit.undo" => !self.wb.can_undo(),
                "edit.redo" => !self.wb.can_redo(),
                _ => false,
            };
            let row = div()
                .id(eid(format!("mi-{i}-{j}")))
                .test_support()
                .flex()
                .items_center()
                .gap_4()
                .px_2()
                .py(px(3.))
                .rounded(px(6.))
                .text_xs()
                .cursor_pointer()
                .hover(|s| s.bg(c(HOVER)))
                .when(off, |d| d.text_color(c(MUTED)))
                .child(div().flex_1().child(item.label))
                .children(
                    item.kbd
                        .map(|k| div().text_size(px(12.)).text_color(c(MUTED)).child(k)),
                )
                .on_click(cx.listener(move |this, _, w, cx| this.run(cmd_id, w, cx)));
            panel = panel.child(row);
        }
        panel
    }
}
