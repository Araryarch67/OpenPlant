//! First-run setup: install the real PlantUML engine (Java + plantuml.jar).

use crate::app::*;
use crate::services::renderer;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::prelude::*;
use gpui_kit::*;

impl OpenPlant {
    pub(crate) fn setup_view(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let jar = renderer::installed_jar(&self.settings);
        let target = renderer::jar_path(&self.settings)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let java = self.setup_java;
        let ready = jar.is_some() && java == Some(true);
        let row = |ok: Option<bool>, name: &'static str, detail: String| {
            let (mark, col) = match ok {
                Some(true) => ("OK", GREEN),
                Some(false) => ("Missing", RED),
                None => ("Checking…", MUTED),
            };
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .w(px(110.))
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(div().w(px(80.)).flex_none().text_color(c(col)).child(mark))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(c(MUTED))
                        .child(detail),
                )
        };
        let busy = self.setup_busy;
        self.modal_backdrop("setup-backdrop", window, cx)
            .child(
                div()
                    .id("setup")
                    .test_support()
                    .w(px(640.))
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(c(LINE))
                    .bg(c(RAISED))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child("Set up PlantUML"))
                    .child(div().text_color(c(MUTED)).child(
                        "OpenPlant renders every diagram (preview, export, layout) with the official \
                         PlantUML engine only. It needs Java 11+ and plantuml.jar; without them nothing renders.",
                    ))
                    .child(row(
                        java,
                        "Java",
                        if java == Some(false) {
                            "Install a JDK/JRE 11+ (e.g. Eclipse Temurin), then Check again.".into()
                        } else {
                            "java on PATH".into()
                        },
                    ))
                    .child(row(
                        Some(jar.is_some()),
                        "plantuml.jar",
                        if jar.is_some() { target } else { format!("will be installed to {target}") },
                    ))
                    .when(!self.setup_msg.is_empty(), |d| {
                        d.child(div().text_xs().text_color(c(FG)).child(self.setup_msg.clone()))
                    })
                    .child(
                        div()
                            .mt_2()
                            .flex()
                            .gap_2()
                            .when(jar.is_none(), |d| {
                                d.child(
                                    disabled(
                                        button(
                                            "setup-install",
                                            if busy {
                                                "Installing…".to_string()
                                            } else {
                                                format!("Install PlantUML {}", renderer::JAR_VERSION)
                                            },
                                        )
                                        .bg(c(BLUE))
                                        .text_color(c(0x10161a)),
                                        busy,
                                    )
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        if !busy {
                                            this.setup_install(w, cx);
                                            cx.notify();
                                        }
                                    })),
                                )
                            })
                            .child(button("setup-check", "Check again").on_click(cx.listener(|this, _, w, cx| {
                                this.setup_check(w, cx);
                                cx.notify();
                            })))
                            .child(div().flex_1())
                            .child(
                                button("setup-done", if ready { "Continue" } else { "Later" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        // Asked again next launch while the jar is missing.
                                        this.setup_open = false;
                                        this.live_text.clear();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}
