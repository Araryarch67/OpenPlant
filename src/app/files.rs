//! Open, import, save and export through native file dialogs.

use super::*;
use crate::model::*;
use crate::workbench::*;
use gpui_kit::*;
use std::path::PathBuf;
use std::time::SystemTime;

pub struct Watch {
    pub path: PathBuf,
    pub mtime: Option<SystemTime>,
    /// Diagrams as last loaded from (or saved to) the file; differs once the
    /// user edits, so an outside change never overwrites their work.
    pub clean: String,
}

fn mtime(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl OpenPlant {
    fn diagrams_json(&self) -> String {
        serde_json::to_string(&self.wb.project.diagrams).unwrap_or_default()
    }

    /// Current diagrams match the followed file (after load, layout or save).
    pub(crate) fn mark_clean(&mut self) {
        let clean = self.diagrams_json();
        if let Some(w) = &mut self.watch {
            w.mtime = mtime(&w.path);
            w.clean = clean;
        }
    }

    /// Reload the followed file when something else rewrote it.
    pub(crate) fn check_watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = &self.watch else { return };
        let now = mtime(&w.path);
        if now.is_none() || now == w.mtime {
            return;
        }
        let path = w.path.clone();
        let dirty = self.diagrams_json() != w.clean;
        if let Some(w) = &mut self.watch {
            w.mtime = now;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if dirty {
            return self.toast(
                ToastKind::Error,
                format!("{name} changed on disk; kept your unsaved edits. Reopen it to see the new version."),
                window,
                cx,
            );
        }
        let keep = self.wb.project.active().name.clone();
        let contents = std::fs::read_to_string(&path);
        self.load_contents(path, contents, false, window, cx);
        // Stay on the diagram the user was looking at.
        if let Some(id) = self
            .wb
            .project
            .diagrams
            .values()
            .find(|d| d.name == keep)
            .map(|d| d.id.clone())
        {
            self.wb.activate_diagram(&id);
        }
        self.mark_clean();
    }

    pub fn open_file(&mut self, puml_only: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(if puml_only {
                "Import PlantUML".into()
            } else {
                "Open".into()
            }),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let contents = std::fs::read_to_string(&path);
            let _ = this.update_in(cx, |this, window, cx| {
                this.load_contents(path, contents, puml_only, window, cx)
            });
        })
        .detach();
    }

    pub fn load_contents(
        &mut self,
        path: PathBuf,
        contents: std::io::Result<String>,
        puml_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let text = match contents {
            Ok(t) => t,
            Err(e) => {
                return self.toast(
                    ToastKind::Error,
                    format!("Could not open {name}: {e}"),
                    window,
                    cx,
                );
            }
        };
        if !puml_only && let Ok(p) = serde_json::from_str::<Project>(&text) {
            self.wb.load_project(p);
            self.wb.file_path = Some(path.clone());
            self.watch = Some(Watch {
                path,
                mtime: None,
                clean: String::new(),
            });
            self.mark_clean();
            self.pending_fit = true;
            return self.toast(ToastKind::Success, format!("Opened {name}."), window, cx);
        }
        if !text.contains("@startuml") {
            return self.toast(
                ToastKind::Error,
                format!("Could not open {name}: not a PlantUML file (no @startuml)."),
                window,
                cx,
            );
        }
        let kind = self.plantuml_type(&text);
        let on_canvas = self.wb.load_plantuml(&text, kind.as_deref());
        let n = self.wb.doc().shapes.len();
        self.watch = Some(Watch {
            path,
            mtime: None,
            clean: String::new(),
        });
        self.mark_clean();
        self.pending_fit = true;
        let msg = if on_canvas {
            self.layout_if_unplaced(&text, window, cx);
            format!("Imported {n} elements from {name}.")
        } else {
            format!("Opened {name} as a PlantUML text diagram.")
        };
        self.toast(ToastKind::Success, msg, window, cx);
    }

    pub fn save(&mut self, save_as: bool, window: &mut Window, cx: &mut Context<Self>) {
        let json = match serde_json::to_string_pretty(&self.wb.project) {
            Ok(j) => j,
            Err(e) => return self.toast(ToastKind::Error, format!("Save failed: {e}"), window, cx),
        };
        if !save_as && let Some(path) = self.wb.file_path.clone() {
            return self.write_file(path, json.into_bytes(), "Project saved.", true, window, cx);
        }
        let name = format!("{}.json", self.wb.project.name);
        self.save_dialog(name, json.into_bytes(), "Project saved.", true, window, cx);
    }

    pub fn save_dialog(
        &mut self,
        name: String,
        bytes: Vec<u8>,
        ok: &'static str,
        is_project: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self
            .wb
            .file_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.write_file(path, bytes, ok, is_project, window, cx)
            });
        })
        .detach();
    }

    pub(crate) fn write_file(
        &mut self,
        path: PathBuf,
        bytes: Vec<u8>,
        ok: &'static str,
        is_project: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                if is_project {
                    self.wb.file_path = Some(path.clone());
                    self.wb.project.modified = false;
                    self.watch = Some(Watch {
                        path,
                        mtime: None,
                        clean: String::new(),
                    });
                    self.mark_clean();
                }
                self.toast(ToastKind::Success, ok, window, cx);
            }
            Err(e) => self.toast(ToastKind::Error, format!("Save failed: {e}"), window, cx),
        }
    }
}
