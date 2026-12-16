//! AI diagram generator tab.

use crate::app::*;
use crate::theme::*;
use crate::ui::icons::*;
use crate::ui::*;
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::*;
use gpui_kit::*;

impl OpenPlant {
    /// One prompt, one Generate button. Provider details stay folded away
    /// behind the "provider · model" link.
    pub(crate) fn ai_tab(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let ai = &self.ai;
        let model = if ai.local {
            ai.local_model.trim().to_string()
        } else {
            ai.model.read(cx).value().trim().to_string()
        };
        let can_run = !ai.busy && !model.is_empty();
        let settings_row = |label: &'static str, el: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().w(px(70.)).flex_none().text_color(c(MUTED)).child(label))
                .child(div().flex_1().min_w_0().child(el))
        };
        let settings = ai.settings_open.then(|| {
            let mut provider = div().flex();
            for (i, b) in segmented("ai-prov", &[("Local (Ollama)", ai.local), ("Cloud API", !ai.local)])
                .into_iter()
                .enumerate()
            {
                provider = provider.child(b.on_click(cx.listener(move |this, _, w, cx| {
                    this.ai.local = i == 0;
                    if this.ai.local && this.ai.local_models.is_empty() {
                        this.ai_refresh_models(w, cx);
                    }
                    cx.notify();
                })));
            }
            let mut col = div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(px(8.))
                .border_1()
                .border_color(c(LINE))
                .bg(c(RAISED))
                .child(settings_row("Provider", provider.into_any_element()));
            if ai.local {
                let current = if ai.local_models.contains(&ai.local_model) {
                    ai.local_model.clone()
                } else {
                    ai.local_models.first().cloned().unwrap_or_else(|| "(no local models found)".into())
                };
                let models: &'static [&'static str] = Box::leak(
                    ai.local_models
                        .iter()
                        .map(|m| &*Box::leak(m.clone().into_boxed_str()))
                        .collect::<Vec<&'static str>>()
                        .into_boxed_slice(),
                );
                col = col
                    .child(settings_row("Endpoint", field(&ai.local_endpoint).into_any_element()))
                    .child(settings_row(
                        "Model",
                        div()
                            .flex()
                            .gap_2()
                            .child(self.select_box("ai-model", current, models, cx))
                            .child(button_sm("ai-refresh", "Refresh").on_click(
                                cx.listener(|this, _, w, cx| this.ai_refresh_models(w, cx)),
                            ))
                            .into_any_element(),
                    ))
                    .when(!ai.models_error.is_empty(), |d| {
                        d.child(div().text_color(c(RED)).child(ai.models_error.clone()))
                    });
            } else {
                col = col
                    .child(settings_row("Endpoint", field(&ai.endpoint).into_any_element()))
                    .child(settings_row("API key", field(&ai.key).into_any_element()))
                    .child(settings_row("Model", field(&ai.model).into_any_element()));
            }
            col.child(div().text_xs().text_color(c(MUTED)).child(
                "OpenAI-compatible APIs (OpenAI, DeepSeek, Ollama, ...). The key stays on this machine.",
            ))
        });
        let generate = disabled(
            div()
                .id("ai-generate")
                .test_support()
                .px(px(18.))
                .py(px(7.))
                .rounded(px(6.))
                .bg(c(BLUE))
                .text_color(c(0x10161a))
                .font_weight(FontWeight::BOLD)
                .cursor_pointer()
                .child(if ai.busy { "Generating…" } else { "Generate" }),
            !can_run,
        )
        .on_click(cx.listener(move |this, _, w, cx| {
            if can_run {
                this.ai_generate(w, cx);
            }
        }));
        // "Local · llama3.1": what will run, and the way to change it.
        let provider_link = div()
            .id("ai-settings")
            .test_support()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_xs()
            .text_color(c(MUTED))
            .cursor_pointer()
            .hover(|s| s.text_color(c(FG)))
            .child(chevron(if ai.settings_open { "down" } else { "right" }, c(MUTED)))
            .child(format!(
                "{} · {}",
                if ai.local { "Local" } else { "Cloud" },
                if model.is_empty() { "choose a model" } else { &model }
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.ai.settings_open = !this.ai.settings_open;
                cx.notify();
            }));
        let examples = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .text_xs()
            .text_color(c(MUTED))
            .child("Try:")
            .children(crate::services::ai::EXAMPLES.iter().enumerate().map(|(i, ex)| {
                let ex = *ex;
                div()
                    .id(("ai-ex", i))
                    .test_support()
                    .cursor_pointer()
                    .underline()
                    .hover(|s| s.text_color(c(BLUE)))
                    .child(ex)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.ai.prompt.update(cx, |s, cx| s.set_value(ex, w, cx));
                        cx.notify();
                    }))
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .max_w(px(820.))
            .child(
                div()
                    .text_color(c(MUTED))
                    .child("Describe the system; the AI writes the diagram and PlantUML checks it."),
            )
            .child(
                div().text_size(px(14.)).child(
                    Textarea::new(&ai.prompt)
                        .h(px(64.))
                        .bg(c(INPUTBG))
                        .border_color(c(LINE)),
                ),
            )
            .child(examples)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(generate)
                    .child(
                        self.check_label("ai-refine", ai.refine, "Change the open diagram", cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ai.refine = !this.ai.refine;
                                cx.notify();
                            })),
                    )
                    .when(!ai.status.is_empty(), |d| {
                        d.child(div().text_color(c(GREEN)).child(ai.status.clone()))
                    })
                    .when(!ai.error.is_empty(), |d| {
                        d.child(div().text_color(c(RED)).child(ai.error.clone()))
                    })
                    .child(div().flex_1())
                    .child(provider_link),
            )
            .children(settings)
            // Only the agent's latest step: the details are noise once it works.
            .when_some(ai.log.last(), |d, l| {
                d.child(
                    div()
                        .id("ai-log")
                        .test_support()
                        .text_xs()
                        .text_color(c(MUTED))
                        .font_family(MONO_FONT)
                        .child(l.clone()),
                )
            })
            .child(div().text_xs().text_color(c(MUTED)).child(
                "Using Claude Code, Cursor or another agent? Connect it with `openplant --mcp` instead.",
            ))
            .into_any_element()
    }
}
