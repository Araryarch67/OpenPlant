//! Relations between shapes.

use super::Shape;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelationKind {
    Association,
    DirectedAssociation,
    Aggregation,
    Composition,
    Generalization,
    Dependency,
    Realization,
    TemplateBinding,
    Containment,
    Connector,
    Link,
    DirectedLink,
    NoteLink,
    FreeLine,
    RoleBinding,
}

impl RelationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Association => "association",
            Self::DirectedAssociation => "directed-association",
            Self::Aggregation => "aggregation",
            Self::Composition => "composition",
            Self::Generalization => "generalization",
            Self::Dependency => "dependency",
            Self::Realization => "realization",
            Self::TemplateBinding => "template-binding",
            Self::Containment => "containment",
            Self::Connector => "connector",
            Self::Link => "link",
            Self::DirectedLink => "directed-link",
            Self::NoteLink => "note-link",
            Self::FreeLine => "free-line",
            Self::RoleBinding => "role-binding",
        }
    }

    pub fn is_dashed(self) -> bool {
        matches!(
            self,
            Self::Dependency
                | Self::Realization
                | Self::TemplateBinding
                | Self::RoleBinding
                | Self::NoteLink
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub id: String,
    pub from: String,
    pub to: String,
    pub kind: RelationKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Multiplicity at the source / target end (`A "1" --> "*" B`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_mult: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_mult: Option<String>,
    /// Arrow as the PlantUML text wrote it (`<|--`, `-left->`, `-[#red]->`),
    /// kept while it still says `kind`: it steers PlantUML's layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<String>,
    /// PlantUML's own drawing of this line, from its latest render.
    #[serde(skip)]
    pub drawn: Option<Arc<DrawnLink>>,
}

type Pt = (f32, f32);

/// A line as PlantUML drew it: its curve, heads and texts, and where the
/// two shapes were at the time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawnLink {
    /// Shape ids and boxes (x, y, w, h) of the two ends.
    pub ends: [(String, [f32; 4]); 2],
    /// Cubic Bezier points, from the `from` end: p0, c, c, p1, c, c, p2 ...
    pub path: Vec<Pt>,
    pub dash: Option<(f32, f32)>,
    pub width: f32,
    pub color: u32,
    /// Outlines, with their fill.
    pub heads: Vec<(Vec<Pt>, Option<u32>)>,
    /// Left end of the baseline, size, text; the label's lines come first.
    pub texts: Vec<(Pt, f32, String)>,
}

fn turn(v: Pt, (from, to): (Pt, Pt)) -> Pt {
    let a = to.1.atan2(to.0) - from.1.atan2(from.0);
    (v.0 * a.cos() - v.1 * a.sin(), v.0 * a.sin() + v.1 * a.cos())
}

impl DrawnLink {
    /// The drawing bent to where the shapes are now. `None` once they moved
    /// so far apart from each other that PlantUML would draw another line.
    pub fn bent(&self, a: &Shape, b: &Shape) -> Option<Self> {
        let [(ida, ra), (idb, rb)] = &self.ends;
        if *ida != a.id || *idb != b.id || self.path.len() < 4 {
            return None;
        }
        let (da, db) = ((a.x - ra[0], a.y - ra[1]), (b.x - rb[0], b.y - rb[1]));
        let mid = |r: &[f32; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let (ca, cb) = (mid(ra), mid(rb));
        let apart = (da.0 - db.0).hypot(da.1 - db.1);
        // 1.5: positions are whole numbers, PlantUML's are not.
        if apart > 1.5 && apart > 0.35 * (ca.0 - cb.0).hypot(ca.1 - cb.1) {
            return None;
        }
        let n = self.path.len() - 1;
        let shift = |p: Pt, t: f32| {
            (p.0 + da.0 + (db.0 - da.0) * t, p.1 + da.1 + (db.1 - da.1) * t)
        };
        let along = |p: &Pt| {
            let d = |q: &Pt| (q.0 - p.0).hypot(q.1 - p.1);
            let i = (0..=n).min_by(|i, j| d(&self.path[*i]).total_cmp(&d(&self.path[*j])));
            i.unwrap_or(0) as f32 / n as f32
        };
        let mut out = self.clone();
        for (i, p) in out.path.iter_mut().enumerate() {
            *p = shift(*p, i as f32 / n as f32);
        }
        for (head, _) in &mut out.heads {
            let i = if head.first().is_some_and(|p| along(p) > 0.5) { n } else { 0 };
            let next = if i == 0 { 1 } else { n - 1 };
            let dir = |path: &[Pt]| (path[next].0 - path[i].0, path[next].1 - path[i].1);
            let dirs = (dir(&self.path), dir(&out.path));
            let (old, new) = (self.path[i], out.path[i]);
            for p in head {
                let v = turn((p.0 - old.0, p.1 - old.1), dirs);
                *p = (new.0 + v.0, new.1 + v.1);
            }
        }
        for (p, ..) in &mut out.texts {
            *p = shift(*p, along(p));
        }
        Some(out)
    }

    /// The curve as straight pieces, for painting and hit testing.
    pub fn polyline(&self) -> Vec<Pt> {
        const STEPS: usize = 14;
        let mut out = vec![self.path[0]];
        for seg in self.path.windows(4).step_by(3) {
            for i in 1..=STEPS {
                let t = i as f32 / STEPS as f32;
                let u = 1.0 - t;
                let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                let sum = |f: fn(&Pt) -> f32| seg.iter().zip(w).map(|(p, w)| f(p) * w).sum();
                out.push((sum(|p| p.0), sum(|p| p.1)));
            }
        }
        out
    }
}
