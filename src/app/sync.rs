//! PlantUML script and markdown documentation sync.

use super::*;
use crate::plantuml::{generate_keyed, generate_plantuml};
use crate::services::renderer::{self, svg_to_png};
use gpui_kit::*;
use std::time::Duration;

/// PNG export scale: 4x PlantUML's 96-dpi units, crisp when printed or zoomed.
const EXPORT_SCALE: f32 = 4.0;

impl OpenPlant {
    pub(crate) fn schedule_puml(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.puml_auto {
            return;
        }
        let text = self.puml_input.read(cx).value().to_string();
        // Text we just wrote from the canvas: nothing to parse.
        if text == self.puml_last_set || text.trim().is_empty() {
            return;
        }
        let jar = renderer::installed_jar(&self.settings).filter(|_| !cfg!(test));
        self.puml_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            let t = text.clone();
            let kind = cx
                .background_executor()
                .spawn(async move { jar.and_then(|j| renderer::diagram_type(&j, &t)) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_puml(&text, kind.as_deref(), window, cx)
            });
        }));
    }

    pub fn apply_puml(
        &mut self,
        text: &str,
        plantuml_type: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if text == generate_plantuml(self.wb.doc()) {
            return;
        }
        if !text.contains("@enduml") {
            self.puml_status = "Waiting for @enduml…".into();
            cx.notify();
            return;
        }
        if self.wb.load_plantuml(text, plantuml_type) {
            let d = self.wb.doc();
            self.puml_status = format!(
                "Parsed {} elements, {} relations onto the canvas.",
                d.shapes.len(),
                d.relations.len()
            );
            self.layout_if_unplaced(text, window, cx);
        } else {
            self.puml_status = "Text diagram: rendered by PlantUML.".into();
        }
        cx.notify();
    }

    /// PlantUML's diagram type for `text`, asked synchronously (file open).
    pub fn plantuml_type(&self, text: &str) -> Option<String> {
        let jar = renderer::installed_jar(&self.settings).filter(|_| !cfg!(test))?;
        renderer::diagram_type(&jar, text)
    }

    /// Text without saved `' pos` comments gets PlantUML's own layout.
    pub fn layout_if_unplaced(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        // UI tests stay hermetic: no Java process behind their back.
        if !cfg!(test) && !text.lines().any(|l| l.trim_start().starts_with("' pos")) {
            self.render_with_plantuml(false, window, cx);
        }
    }

    /// Lays the canvas out like the real PlantUML: positions/colors of its
    /// render are copied onto the shapes (one undo step).
    /// `user`: clicked by the user, so report problems instead of staying quiet.
    pub fn render_with_plantuml(
        &mut self,
        user: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(jar) = renderer::installed_jar(&self.settings) else {
            if user {
                self.setup_open = true;
                self.setup_check(window, cx);
                cx.notify();
            }
            return;
        };
        // Same text as the live render, so layout boxes match the sprites.
        let (text, keys) = generate_keyed(self.wb.doc());
        let diagram = self.wb.project.active_diagram_id.clone();
        self.puml_status = "Rendering with PlantUML…".into();
        let task = cx.background_executor().spawn(async move {
            renderer::render_svg(&jar, &text).map(|svg| renderer::parse_layout(&svg))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(placed) => {
                        let mut n = 0;
                        if this.wb.project.active_diagram_id == diagram {
                            this.wb.checkpoint();
                            n = renderer::apply_layout(
                                this.wb.project.active_mut(),
                                &keys,
                                &placed,
                            );
                            this.wb.touch();
                            this.pending_fit = true;
                            if !user {
                                // Automatic layout of a freshly loaded file is not a user edit.
                                this.mark_clean();
                            }
                        }
                        this.puml_status =
                            format!("Rendered by PlantUML ({n} shapes laid out, Ctrl+Z to undo).");
                    }
                    Err(e) => {
                        this.puml_status = format!("PlantUML: {e}");
                        if user {
                            this.toast(ToastKind::Error, format!("PlantUML: {e}"), window, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// SVG/PNG export, rendered by plantuml.jar off the UI thread. SVG is
    /// PlantUML's vector output; PNG is that SVG rasterised at 4x (HD).
    pub fn export_rendered(&mut self, png: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(jar) = renderer::installed_jar(&self.settings) else {
            self.setup_open = true;
            self.setup_check(window, cx);
            return self.toast(ToastKind::Error, "Export needs PlantUML.", window, cx);
        };
        let text = generate_plantuml(self.wb.doc());
        let name = format!("{}.{}", self.wb.doc().name, if png { "png" } else { "svg" });
        let task = cx.background_executor().spawn(async move {
            let svg = renderer::render_svg(&jar, &text)?;
            if png {
                svg_to_png(&svg, EXPORT_SCALE)
            } else {
                Ok(svg.into_bytes())
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(bytes) => {
                    let ok = if png { "PNG exported." } else { "SVG exported." };
                    this.save_dialog(name, bytes, ok, false, window, cx)
                }
                Err(e) => this.toast(ToastKind::Error, format!("Export failed: {e}"), window, cx),
            });
        })
        .detach();
    }

    pub fn setup_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.setup_java = None;
        let task = cx
            .background_executor()
            .spawn(async { renderer::java_ok() });
        cx.spawn_in(window, async move |this, cx| {
            let ok = task.await;
            let _ = this.update(cx, |this, cx| {
                this.setup_java = Some(ok);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn setup_install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dest) = renderer::jar_path(&self.settings) else {
            self.setup_msg = "No home folder found to install into.".into();
            return;
        };
        self.setup_busy = true;
        self.setup_msg = format!("Downloading PlantUML {} (~28 MB)…", renderer::JAR_VERSION);
        let task = cx
            .background_executor()
            .spawn(async move { renderer::install_jar(&dest).map(|_| dest) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.setup_busy = false;
                match result {
                    Ok(p) => {
                        this.setup_msg = format!("Installed to {}.", p.display());
                        this.live_text.clear();
                        if this.setup_java == Some(true) {
                            this.setup_open = false;
                            this.toast(ToastKind::Success, "PlantUML is ready.", window, cx);
                            this.render_with_plantuml(false, window, cx);
                        }
                    }
                    Err(e) => this.setup_msg = format!("Download failed: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Canvas -> text: keep the script in step unless the user is typing.
    pub fn sync_puml_from_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.puml_follow || self.wb.bottom_tab.as_deref() != Some("puml") {
            return;
        }
        let generated = generate_plantuml(self.wb.doc());
        let focused = self.puml_input.read(cx).focus_handle(cx).is_focused(window);
        if !focused && generated != self.puml_last_set {
            self.puml_last_set = generated.clone();
            self.puml_input
                .update(cx, |s, cx| s.set_value(generated, window, cx));
        }
    }

    pub fn load_puml_from_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let generated = generate_plantuml(self.wb.doc());
        self.puml_last_set = generated.clone();
        self.puml_input
            .update(cx, |s, cx| s.set_value(generated, window, cx));
        self.puml_status = "Loaded from canvas.".into();
    }

    pub fn sync_md(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = &self.wb.project.active_diagram_id;
        let doc = self.wb.node_docs.get(id).cloned().unwrap_or_default();
        if doc != self.md_doc {
            self.md_doc = doc.clone();
            self.md_input
                .update(cx, |s, cx| s.set_value(doc, window, cx));
        }
    }
}
