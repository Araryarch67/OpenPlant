//! AI diagram generator (OpenAI-compatible chat API; local Ollama or cloud).

use crate::app::OpenPlant;
use crate::plantuml::generate_plantuml;
use crate::services::renderer::{installed_jar, validate};
use crate::services::settings::Settings;
use crate::workbench::ToastKind;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::*;
use serde_json::{Value, json};

pub const MAX_STEPS: usize = 3;

pub const SYSTEM: &str = "You are the diagram agent of OpenPlant, a UML editor that round-trips PlantUML. Reply with ONLY one PlantUML diagram from @startuml to @enduml: no prose, no markdown fences.";

pub const EXAMPLES: &[&str] = &[
    "Online shop with customers, orders and products",
    "Library with books, members and loans",
    "Blog platform with posts, authors and comments",
];

pub struct AiState {
    pub local: bool,
    pub prompt: Entity<TextareaState>,
    pub endpoint: Entity<InputState>,
    pub local_endpoint: Entity<InputState>,
    pub key: Entity<InputState>,
    pub model: Entity<InputState>,
    pub local_model: String,
    /// Leaked once per refresh: the dropdown takes static options.
    pub local_models: &'static [&'static str],
    pub models_error: String,
    /// Asking Ollama for its models.
    pub loading: bool,
    /// The running generation; dropping it stops it.
    pub task: Option<Task<()>>,
    pub busy: bool,
    pub error: String,
    pub status: String,
    /// Change the open diagram instead of starting a new one.
    pub refine: bool,
    /// One line per agent step; the latest shows next to the button.
    pub log: Vec<String>,
}

impl AiState {
    pub fn new(s: &Settings, window: &mut Window, cx: &mut App) -> Self {
        let field = |v: &str, ph: &str, window: &mut Window, cx: &mut App| {
            let (v, ph) = (v.to_string(), ph.to_string());
            cx.new(|cx| InputState::new(window, cx).default_value(v).placeholder(ph))
        };
        Self {
            local: s.ai_provider != "cloud",
            prompt: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder("A library where members borrow books and pay late fees")
            }),
            endpoint: field(&s.ai_endpoint, "https://api.openai.com/v1", window, cx),
            local_endpoint: field(
                &s.ai_local_endpoint,
                "http://localhost:11434/v1",
                window,
                cx,
            ),
            key: {
                let v = s.ai_key.clone();
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .masked(true)
                        .default_value(v)
                        .placeholder("sk-... (stored only on this machine)")
                })
            },
            model: field(&s.ai_model, "gpt-4o-mini", window, cx),
            local_model: s.ai_local_model.clone(),
            local_models: &[],
            models_error: String::new(),
            loading: false,
            task: None,
            busy: false,
            error: String::new(),
            status: String::new(),
            refine: false,
            log: vec![],
        }
    }
}

pub(crate) fn api_root(base: &str) -> String {
    base.trim_end_matches('/')
        .trim_end_matches("/v1")
        .to_string()
}

impl OpenPlant {
    pub fn ai_refresh_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = api_root(&self.ai.local_endpoint.read(cx).value());
        self.ai.models_error.clear();
        self.ai.loading = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let mut res = ureq::get(&format!("{root}/api/tags"))
                .call()
                .map_err(|e| e.to_string())?;
            let v: Value = res.body_mut().read_json().map_err(|e| e.to_string())?;
            Ok::<Vec<String>, String>(
                v["models"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|m| m["name"].as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.ai.loading = false;
                match result {
                    Ok(names) => {
                        if !names.is_empty() && !names.contains(&this.ai.local_model) {
                            this.ai.local_model = names[0].clone();
                        }
                        let names: Vec<&'static str> =
                            names.into_iter().map(|n| &*n.leak()).collect();
                        this.ai.local_models = names.leak();
                    }
                    Err(_) => {
                        this.ai.local_models = &[];
                        this.ai.models_error =
                            "Ollama is not running. Start it and press Refresh, or use a cloud API."
                                .into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// What keeps Generate from running, in words that say how to fix it.
    pub fn ai_missing(&self, cx: &App) -> Option<&str> {
        let ai = &self.ai;
        if !ai.local {
            return ai
                .model
                .read(cx)
                .value()
                .trim()
                .is_empty()
                .then_some("Enter a model name on the right.");
        }
        if !ai.models_error.is_empty() {
            Some(&ai.models_error)
        } else if ai.loading {
            Some("Looking for Ollama models…")
        } else if ai.local_models.is_empty() {
            Some("Ollama has no models yet. Run \"ollama pull llama3.1\", then press Refresh.")
        } else {
            None
        }
    }

    pub fn ai_stop(&mut self, cx: &mut Context<Self>) {
        self.ai.task = None;
        self.ai.busy = false;
        self.ai.status = "Stopped. Nothing was changed.".into();
        cx.notify();
    }

    /// Agent loop: draft -> check (OpenPlant parser + real PlantUML) -> feed
    /// the problems back -> fix, up to `MAX_STEPS` rounds. Each round is
    /// logged in the AI tab; the best parseable draft lands on the canvas.
    pub fn ai_generate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let no_prompt = self.ai.prompt.read(cx).value().trim().is_empty();
        if self.ai.busy || no_prompt || self.ai_missing(cx).is_some() {
            return;
        }
        let local = self.ai.local;
        let base = if local {
            self.ai.local_endpoint.read(cx).value()
        } else {
            self.ai.endpoint.read(cx).value()
        };
        let base = base.trim_end_matches('/').to_string();
        let model = if local {
            self.ai.local_model.trim().to_string()
        } else {
            self.ai.model.read(cx).value().trim().to_string()
        };
        let key = self.ai.key.read(cx).value().trim().to_string();
        let prompt = self.ai.prompt.read(cx).value().to_string();
        // Remember provider settings for the next session.
        self.settings.ai_provider = if local {
            "local".into()
        } else {
            "cloud".into()
        };
        self.settings.ai_endpoint = self.ai.endpoint.read(cx).value().to_string();
        self.settings.ai_local_endpoint = self.ai.local_endpoint.read(cx).value().to_string();
        self.settings.ai_key = key.clone();
        self.settings.ai_model = self.ai.model.read(cx).value().to_string();
        self.settings.ai_local_model = self.ai.local_model.clone();
        self.settings.save();
        // Where the result goes, even if another diagram is opened meanwhile.
        let refine = self.ai.refine;
        let target = self.wb.project.active_diagram_id.clone();
        let user = if refine {
            let current: String = generate_plantuml(self.wb.doc())
                .lines()
                .filter(|l| !l.trim_start().starts_with("' pos"))
                .map(|l| format!("{l}\n"))
                .collect();
            format!(
                "Current diagram:\n{current}\nChange it as follows and reply with the full updated diagram:\n{prompt}"
            )
        } else {
            prompt
        };
        let jar = installed_jar(&self.settings);
        self.ai.busy = true;
        self.ai.error.clear();
        self.ai.status.clear();
        self.ai.log.clear();
        cx.notify();
        let llm = Llm {
            base,
            key: (!local).then_some(key),
            model,
        };
        self.ai.task = Some(cx.spawn_in(window, async move |this, cx| {
            let log = |cx: &mut AsyncWindowContext, line: String| {
                let _ = this.update(cx, |this, cx| {
                    this.ai.log.push(line);
                    cx.notify();
                });
            };
            let mut messages = vec![json!({"role": "system", "content": format!("{SYSTEM}\n{}", crate::plantuml::GUIDE)}), json!({"role": "user", "content": user})];
            // (text, issues) of the best parseable draft so far.
            let mut best: Option<(String, usize)> = None;
            let mut failure = None;
            for step in 1..=MAX_STEPS {
                log(cx, format!("{step}. Drafting with {}…", llm.model));
                let (l, m) = (llm.clone(), messages.clone());
                let reply = match cx.background_executor().spawn(async move { l.chat(&m) }).await {
                    Ok(r) => r,
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                };
                let text = extract_plantuml(&reply);
                let (t, j) = (text.clone(), jar.clone());
                let issues = cx
                    .background_executor()
                    .spawn(async move { validate(&t, j.as_deref()) })
                    .await;
                if text.contains("@startuml")
                    && best.as_ref().is_none_or(|(_, n)| issues.len() <= *n)
                {
                    best = Some((text.clone(), issues.len()));
                }
                if issues.is_empty() {
                    log(cx, format!("{step}. Valid{}.", if jar.is_some() { " (checked by PlantUML)" } else { "" }));
                    break;
                }
                log(cx, format!("{step}. {} issue(s): {}", issues.len(), issues.join(" | ")));
                if step < MAX_STEPS {
                    messages.push(json!({"role": "assistant", "content": reply}));
                    messages.push(json!({"role": "user", "content": format!(
                        "That diagram has problems:\n- {}\nFix them and reply with the full corrected diagram only.",
                        issues.join("\n- ")
                    )}));
                }
            }
            let kind = match (&best, jar) {
                (Some((t, _)), Some(j)) => {
                    let t = t.clone();
                    cx.background_executor()
                        .spawn(async move { crate::services::renderer::diagram_type(&j, &t) })
                        .await
                }
                _ => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.ai.busy = false;
                match (best, failure) {
                    (Some((text, left)), _) => {
                        if refine {
                            this.wb.activate_diagram(&target);
                        } else {
                            this.wb.add_diagram("Class");
                        }
                        let what = if this.wb.load_plantuml(&text, kind.as_deref()) {
                            this.layout_if_unplaced(&text, window, cx);
                            let d = this.wb.doc();
                            format!("{} elements, {} relations", d.shapes.len(), d.relations.len())
                        } else {
                            "a PlantUML text diagram".to_string()
                        };
                        this.pending_fit = true;
                        this.ai.status = if left == 0 {
                            format!("Generated {what}.")
                        } else {
                            format!("Generated {what} ({left} issue(s) left).")
                        };
                        this.toast(ToastKind::Success, format!("AI generated {what}."), window, cx);
                    }
                    (None, Some(e)) => {
                        this.ai.error = e.clone();
                        this.toast(ToastKind::Error, format!("AI generate failed: {e}"), window, cx);
                    }
                    (None, None) => this.ai.error = "AI returned no parseable diagram.".into(),
                }
                cx.notify();
            });
        }));
    }
}

#[derive(Clone)]
struct Llm {
    base: String,
    key: Option<String>,
    model: String,
}

impl Llm {
    fn chat(&self, messages: &[Value]) -> Result<String, String> {
        let body = json!({"model": self.model, "temperature": 0.2, "messages": messages});
        let mut req = ureq::post(&format!("{}/chat/completions", self.base))
            .header("Content-Type", "application/json");
        if let Some(k) = self.key.as_deref().filter(|k| !k.is_empty()) {
            req = req.header("Authorization", &format!("Bearer {k}"));
        }
        let mut res = req.send_json(&body).map_err(|e| e.to_string())?;
        let v: Value = res.body_mut().read_json().map_err(|e| e.to_string())?;
        Ok(v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string())
    }
}

/// The `@startuml ... @enduml` block of a reply (fences and prose dropped).
pub(crate) fn extract_plantuml(reply: &str) -> String {
    match (reply.find("@startuml"), reply.rfind("@enduml")) {
        (Some(a), Some(b)) if b > a => reply[a..b + 7].to_string(),
        _ => reply
            .lines()
            .filter(|l| !l.trim_start().starts_with("```"))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's `test` macro would shadow `#[test]`.
    use super::extract_plantuml;

    #[test]
    fn extracts_block_from_chatty_reply() {
        let r = "Sure!\n```plantuml\n@startuml\nclass A\n@enduml\n```\nDone.";
        assert_eq!(extract_plantuml(r), "@startuml\nclass A\n@enduml");
        assert_eq!(extract_plantuml("```\nclass A\n```"), "class A");
    }
}
