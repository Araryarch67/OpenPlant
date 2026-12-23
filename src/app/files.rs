//! Open, import, save and export through native file dialogs.

use super::*;
use crate::model::*;
use crate::plantuml::generate_plantuml;
use crate::services::renderer;
use crate::workbench::*;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// File shown in the window, followed for outside changes (e.g. MCP agents).
pub struct Watch {
    pub path: PathBuf,
    pub mtime: Option<SystemTime>,
}

/// Runs once unsaved changes are saved or given up.
type Next = Box<dyn FnOnce(&mut OpenPlant, &mut Window, &mut Context<OpenPlant>)>;

#[derive(Clone, Copy, PartialEq)]
enum Load {
    /// Replace the whole project.
    Open,
    /// Add a diagram to the project.
    Import,
    /// The followed file changed on disk.
    Reload,
}

/// A file read off the UI thread, with PlantUML's verdict on its type.
struct Loaded {
    path: PathBuf,
    /// Taken before reading, so a write during the read shows up later.
    mtime: Option<SystemTime>,
    contents: std::io::Result<String>,
    kind: Option<String>,
}

impl Loaded {
    fn read(path: PathBuf, jar: Option<PathBuf>) -> Self {
        let mtime = mtime(&path);
        let contents = std::fs::read_to_string(&path);
        let kind = contents
            .as_ref()
            .ok()
            .filter(|t| t.contains("@startuml") && !t.trim_start().starts_with('{'))
            .and_then(|t| renderer::diagram_type(&jar?, t));
        Self {
            path,
            mtime,
            contents,
            kind,
        }
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn is_puml(p: &Path) -> bool {
    p.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_lowercase();
        matches!(e.as_str(), "puml" | "plantuml" | "pu" | "iuml" | "wsd")
    })
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

impl OpenPlant {
    /// What saving would keep, without view state (active diagram, zoom).
    fn state_json(&self) -> String {
        let p = self.wb.to_save();
        serde_json::to_string(&(p.diagrams, p.docs, p.attrs)).unwrap_or_default()
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.state_json() != self.clean
    }

    /// The project matches its file (after load, layout or save).
    pub(crate) fn mark_clean(&mut self) {
        self.clean = self.state_json();
        self.wb.project.modified = false;
    }

    /// Runs `next`, first asking what to do with unsaved changes.
    pub(crate) fn guard_unsaved(
        &mut self,
        next: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_dirty() {
            return next(self, window, cx);
        }
        if std::mem::replace(&mut self.asking, true) {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Save your changes first?",
            Some("Changes you don't save are lost."),
            &["Save", "Don't Save", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.asking = false;
                match answer {
                    Ok(0) => this.save(false, Some(Box::new(next)), window, cx),
                    Ok(1) => next(this, window, cx),
                    _ => {}
                }
            });
        })
        .detach();
    }

    /// Reload the followed file when something else rewrote it.
    pub(crate) fn check_watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = &mut self.watch else { return };
        let now = mtime(&w.path);
        if now.is_none() || now == w.mtime {
            return;
        }
        w.mtime = now;
        let path = w.path.clone();
        self.load(path, Load::Reload, window, cx);
    }

    pub fn open_file(&mut self, import: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(if import {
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
            let how = if import { Load::Import } else { Load::Open };
            let _ = this.update_in(cx, |this, window, cx| this.load(path, how, window, cx));
        })
        .detach();
    }

    /// `openplant <file>`: open a project or PlantUML file at startup.
    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.load(path, Load::Open, window, cx);
    }

    fn load(&mut self, path: PathBuf, how: Load, window: &mut Window, cx: &mut Context<Self>) {
        let jar = renderer::installed_jar(&self.settings).filter(|_| !cfg!(test));
        let task = cx
            .background_executor()
            .spawn(async move { Loaded::read(path, jar) });
        // A newer load replaces one still in flight.
        self.load_task = Some(cx.spawn_in(window, async move |this, cx| {
            let file = task.await;
            let _ = this.update_in(cx, |this, window, cx| this.finish_load(file, how, window, cx));
        }));
    }

    fn finish_load(
        &mut self,
        file: Loaded,
        how: Load,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = file_name(&file.path);
        if how == Load::Reload {
            // Another file was opened while this one was read.
            if self.watch.as_ref().is_none_or(|w| w.path != file.path) {
                return;
            }
            if self.is_dirty() {
                return self.toast(
                    ToastKind::Error,
                    format!("{name} changed on disk; kept your unsaved edits. Reopen it to see the new version."),
                    window,
                    cx,
                );
            }
        }
        let text = match file.contents {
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
        let project = serde_json::from_str::<Project>(&text)
            .ok()
            .filter(|p| how != Load::Import && p.diagrams.contains_key(&p.active_diagram_id));
        if project.is_none() && !text.contains("@startuml") {
            return self.toast(
                ToastKind::Error,
                format!("Could not open {name}: not a PlantUML file (no @startuml)."),
                window,
                cx,
            );
        }
        let is_project = project.is_some();
        let mut on_canvas = false;
        if let Some(p) = project {
            let looking_at = self.wb.project.active_diagram_id.clone();
            self.wb.load_project(p);
            if how == Load::Reload {
                self.wb.activate_diagram(&looking_at);
            }
        } else {
            match how {
                Load::Open => {
                    self.wb.reset();
                    let root = self.wb.project.root.id.clone();
                    let stem = file.path.file_stem().unwrap_or_default().to_string_lossy();
                    self.wb.rename_node(&root, &stem);
                }
                Load::Import => self.wb.add_diagram("Class"),
                Load::Reload => {}
            }
            on_canvas = self.wb.load_plantuml(&text, file.kind.as_deref());
        }
        self.prop.node = None;
        if how != Load::Import {
            self.wb.file_path = Some(file.path.clone());
            self.watch = Some(Watch {
                path: file.path,
                mtime: file.mtime,
            });
            self.mark_clean();
        }
        self.pending_fit = true;
        let verb = match how {
            Load::Open => "Opened",
            Load::Import => "Imported",
            Load::Reload => "Reloaded",
        };
        let msg = if is_project {
            format!("{verb} {name}.")
        } else if on_canvas {
            let n = self.wb.doc().shapes.len();
            self.layout_if_unplaced(&text, window, cx);
            format!("{verb} {name}: {n} elements.")
        } else {
            format!("{verb} {name} as a PlantUML text diagram.")
        };
        self.toast(ToastKind::Success, msg, window, cx);
    }

    /// Writes back to the open file, `.puml` or project; asks for a name when
    /// there is none. `next` runs only after a successful save.
    pub(crate) fn save(
        &mut self,
        save_as: bool,
        next: Option<Next>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !save_as
            && let Some(path) = self.wb.file_path.clone()
            && (!is_puml(&path) || self.fits_puml())
        {
            return self.write_project(path, next, window, cx);
        }
        let name = format!("{}.json", self.wb.project.name);
        self.ask_path(
            name,
            move |this, path, window, cx| this.write_project(path, next, window, cx),
            window,
            cx,
        );
    }

    /// A `.puml` file holds one diagram and no documentation or attributes.
    fn fits_puml(&self) -> bool {
        let p = self.wb.to_save();
        p.diagrams.len() == 1 && p.docs.is_empty() && p.attrs.is_empty()
    }

    fn write_project(
        &mut self,
        path: PathBuf,
        next: Option<Next>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bytes = if !is_puml(&path) {
            serde_json::to_string_pretty(&self.wb.to_save()).map_err(|e| e.to_string())
        } else if self.fits_puml() {
            Ok(generate_plantuml(self.wb.doc()))
        } else {
            Err("a .puml file holds a single diagram without documentation. Save as .json, or use Export PlantUML".into())
        };
        let written = bytes.and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string()));
        if let Err(e) = written {
            return self.toast(ToastKind::Error, format!("Save failed: {e}."), window, cx);
        }
        self.wb.file_path = Some(path.clone());
        self.watch = Some(Watch {
            mtime: mtime(&path),
            path,
        });
        self.mark_clean();
        self.toast(ToastKind::Success, "Project saved.", window, cx);
        if let Some(next) = next {
            next(self, window, cx);
        }
    }

    pub fn export(
        &mut self,
        name: String,
        bytes: Vec<u8>,
        ok: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask_path(
            name,
            move |this, path, window, cx| match std::fs::write(&path, bytes) {
                Ok(()) => this.toast(ToastKind::Success, ok, window, cx),
                Err(e) => this.toast(ToastKind::Error, format!("Save failed: {e}"), window, cx),
            },
            window,
            cx,
        );
    }

    fn ask_path(
        &mut self,
        name: String,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self
            .wb
            .file_path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let _ = this.update_in(cx, |this, window, cx| then(this, path, window, cx));
        })
        .detach();
    }
}
