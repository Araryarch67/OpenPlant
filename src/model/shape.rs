//! Shapes: kinds, style, geometry helpers.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    Class,
    Interface,
    Actor,
    Database,
    Package,
    Note,
    Component,
    Box,
    Usecase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Right,
    Left,
    Top,
    Bottom,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Left => "left",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dash: Option<Dash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
}

pub const DEFAULT_FILL: &str = "#f1f1f1";

pub const DEFAULT_STROKE: &str = "#181818";

pub const DEFAULT_TEXT: &str = "#000000";

pub const DEFAULT_FONT: &str = "Space Grotesk, sans-serif";

pub const DEFAULT_FONT_SIZE: f32 = 14.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    pub id: String,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<ShapeKind>,
    /// Original toolbox label (e.g. "Enumeration", "Queue"); drives the
    /// PlantUML keyword and the exact glyph drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_side: Option<Side>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_of: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<ShapeStyle>,
    /// Class members, one per line: attributes, or operations (with `(`),
    /// split into compartments the way PlantUML does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// Name the PlantUML text uses for this shape, when it chose one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// `<<text>>` of the PlantUML declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stereo: Option<String>,
}

/// `--`, `==`, `..`, `__` between class members.
pub fn is_separator(m: &str) -> bool {
    m.len() >= 2 && m.chars().all(|c| "-=._ ".contains(c))
}

/// Height of one member row in a class box.
pub const MEMBER_ROW: f32 = 18.0;

/// Geometry of a class box: separator lines and where things go.
pub struct ClassBox<'a> {
    pub stereotype: Option<&'static str>,
    pub name_baseline: f32,
    pub sep1: f32,
    pub sep2: f32,
    pub attrs: Vec<&'a str>,
    pub ops: Vec<&'a str>,
    pub min_h: f32,
    pub min_w: f32,
}

impl Shape {
    /// «stereotype» drawn above the name of class-family shapes.
    pub fn stereotype(&self) -> Option<&'static str> {
        match self.tool.as_deref() {
            Some("Interface") => Some("interface"),
            Some("Enumeration") => Some("enumeration"),
            Some("Annotation") => Some("annotation"),
            Some("Abstract Class") => Some("abstract"),
            _ => None,
        }
    }

    pub fn class_box(&self) -> ClassBox<'_> {
        let stereotype = self.stereotype();
        let lines = self.label.split('\n').count() as f32;
        let top = if stereotype.is_some() { 14.0 } else { 0.0 };
        let sep1 = 30.0 + top + (lines - 1.0) * 15.0;
        let (attrs, ops): (Vec<&str>, Vec<&str>) = self
            .members
            .iter()
            .map(String::as_str)
            .filter(|m| !is_separator(m) && !m.starts_with('\''))
            .partition(|m| !m.contains('('));
        let block = |n: usize| {
            if n == 0 {
                10.0
            } else {
                n as f32 * MEMBER_ROW + 8.0
            }
        };
        let sep2 = if self.members.is_empty() {
            (self.h - 28.0).max(sep1 + 10.0)
        } else {
            sep1 + block(attrs.len())
        };
        let longest = self
            .members
            .iter()
            .map(|m| m.chars().count())
            .chain(self.label.split('\n').map(|l| l.chars().count()))
            .chain(stereotype.map(|s| s.len() + 2))
            .max()
            .unwrap_or(0);
        ClassBox {
            stereotype,
            name_baseline: 20.0 + top,
            sep1,
            sep2,
            min_h: sep2 + block(ops.len()),
            min_w: (longest as f32 * 8.2 + 24.0).max(120.0),
            attrs,
            ops,
        }
    }

    /// Grow a class box so its members fit (never shrinks).
    pub fn fit_members(&mut self) {
        if matches!(self.kind(), ShapeKind::Class | ShapeKind::Interface)
            && (!self.members.is_empty() || self.stereotype().is_some())
        {
            let b = self.class_box();
            let (w, h) = (b.min_w, b.min_h);
            self.w = self.w.max(w);
            self.h = self.h.max(h);
        }
    }
    pub fn kind(&self) -> ShapeKind {
        self.kind.unwrap_or(ShapeKind::Class)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}
