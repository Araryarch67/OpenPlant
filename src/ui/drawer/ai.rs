//! AI diagram generator tab: what to draw on the left, which model on the
//! right.

use crate::app::*;
use crate::theme::*;
use crate::ui::*;
use crate::workbench::ToastKind;
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::*;
use gpui_kit::*;

impl OpenPlant {
    pub(crate) fn ai_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .size_full()
            .gap_4()
            .child(self.ai_composer(cx))
            .child(div().w(px(1.)).h_full().flex_none().bg(c(LINE)))
            .child(self.ai_model_panel(cx))
            .into_any_element()
    }

    /// New/change switch, prompt, then one row with the state and Generate.
    fn ai_composer(&self, cx: &mut Context<Self>) -> Div {
        let ai = &self.ai;
        let mut mode = div().flex().flex_none();
        let modes = [("New diagram", !ai.refine), ("Change this diagram", ai.refine)];
        for (i, b) in segmented("ai-mode", &modes).into_iter().enumerate() {
            mode = mode.child(b.on_click(cx.listener(move |this, _, _, cx| {
                this.ai.refine = i == 1;
                cx.notify();
            })));
        }
        let what = if ai.refine {
            format!("Describe what to change in \"{}\".", self.wb.doc().name)
        } else {
            "Describe what to draw. Your open diagram stays as it is.".to_string()
        };
        let empty = ai.prompt.read(cx).value().trim().is_empty();
        let missing = self.ai_missing(cx);
        let ready = missing.is_none() && !empty;

        // One line of state: error, progress, result, or what is missing.
        let (color, line) = if ai.busy {
            (FG, ai.log.last().cloned().unwrap_or_else(|| "Starting…".into()))
        } else if !ai.error.is_empty() {
            (RED, ai.error.clone())
        } else if let Some(m) = missing {
            (YELLOW, m.to_string())
        } else if !ai.status.is_empty() {
            (GREEN, ai.status.clone())
        } else {
            (MUTED, "PlantUML checks the result; mistakes go back to the model.".into())
        };
        let run = div()
            .id("ai-generate")
            .test_support()
            .flex_none()
            .px(px(20.))
            .py(px(8.))
            .rounded(px(6.))
            .font_weight(FontWeight::BOLD);
        let run = if ai.busy {
            run.bg(c(RAISED))
                .border_1()
                .border_color(c(LINE))
                .cursor_pointer()
                .hover(|s| s.bg(c(HOVER)))
                .child("Stop")
        } else if ready {
            run.bg(c(BLUE))
                .text_color(c(0x10161a))
                .cursor_pointer()
                .hover(|s| s.bg(ca(BLUE, 0.85)))
                .child(if ai.refine { "Apply change" } else { "Generate" })
        } else {
            run.bg(c(RAISED))
                .text_color(c(MUTED))
                .child(if ai.refine { "Apply change" } else { "Generate" })
        }
        .on_click(cx.listener(|this, _, w, cx| {
            if this.ai.busy {
                this.ai_stop(cx);
            } else {
                this.ai_generate(w, cx);
            }
        }));
        let examples = (empty && !ai.refine).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(crate::services::ai::EXAMPLES.iter().enumerate().map(|(i, ex)| {
                    let ex = *ex;
                    button_sm(("ai-ex", i), ex).on_click(cx.listener(move |this, _, w, cx| {
                        this.ai.prompt.update(cx, |s, cx| s.set_value(ex, w, cx));
                        cx.notify();
                    }))
                }))
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            // Ctrl+Enter sends, as in other prompt boxes.
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| {
                if ev.keystroke.key == "enter" && ev.keystroke.modifiers.secondary() {
                    cx.stop_propagation();
                    this.ai_generate(w, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(mode)
                    .child(div().min_w_0().truncate().text_color(c(MUTED)).child(what)),
            )
            .child(
                div().flex_1().min_h(px(64.)).text_size(px(15.)).child(
                    Textarea::new(&ai.prompt)
                        .h(relative(1.))
                        .bg(c(INPUTBG))
                        .border_color(c(LINE)),
                ),
            )
            .children(examples)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("ai-state")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .line_clamp(2)
                            .text_color(c(color))
                            .child(line),
                    )
                    .when(ready && !ai.busy, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_size(px(12.))
                                .text_color(c(MUTED))
                                .child("Ctrl+Enter"),
                        )
                    })
                    .child(run),
            )
    }

    /// Provider, model and connection: always in view, so it is clear what
    /// will run and what is missing.
    fn ai_model_panel(&self, cx: &mut Context<Self>) -> Div {
        let ai = &self.ai;
        let row = |label: &'static str, el: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(div().w(px(64.)).flex_none().text_color(c(MUTED)).child(label))
                .child(div().flex_1().min_w_0().child(el))
        };
        let mut provider = div().flex();
        let providers = [("Ollama, on this computer", ai.local), ("Cloud API", !ai.local)];
        for (i, b) in segmented("ai-prov", &providers).into_iter().enumerate() {
            provider = provider.child(b.on_click(cx.listener(move |this, _, w, cx| {
                this.ai.local = i == 0;
                this.ai.error.clear();
                if this.ai.local && this.ai.local_models.is_empty() {
                    this.ai_refresh_models(w, cx);
                }
                cx.notify();
            })));
        }
        let mut col = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(380.))
            .gap(px(8.))
            .child(provider);
        if ai.local {
            let label = if ai.loading {
                "Looking for models…"
            } else if ai.local_models.is_empty() {
                "No models found"
            } else {
                ai.local_model.as_str()
            };
            col = col
                .child(row(
                    "Model",
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.select_box("ai-model", label.into(), ai.local_models, cx))
                        .child(button("ai-refresh", "Refresh").on_click(
                            cx.listener(|this, _, w, cx| this.ai_refresh_models(w, cx)),
                        ))
                        .into_any_element(),
                ))
                .child(row("Address", field(&ai.local_endpoint).into_any_element()));
        } else {
            col = col
                .child(row("Model", field(&ai.model).into_any_element()))
                .child(row("API key", field(&ai.key).into_any_element()))
                .child(row("Address", field(&ai.endpoint).into_any_element()))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(c(MUTED))
                        .child("Any OpenAI-compatible API. The key stays on this computer."),
                );
        }
        col.child(div().flex_1()).child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.))
                        .text_color(c(MUTED))
                        .child("Claude Code can draw here too, over MCP."),
                )
                .child(
                    button_sm("ai-copy-mcp", "Copy setup command").on_click(cx.listener(
                        |this, _, w, cx| {
                            let exe = std::env::current_exe().unwrap_or_else(|_| "openplant".into());
                            let cmd = format!(
                                "claude mcp add openplant -- \"{}\" --mcp",
                                exe.display()
                            );
                            cx.write_to_clipboard(ClipboardItem::new_string(cmd));
                            this.toast(
                                ToastKind::Success,
                                "Copied. Paste it in a terminal to connect Claude Code.",
                                w,
                                cx,
                            );
                        },
                    )),
                ),
        )
    }
}
