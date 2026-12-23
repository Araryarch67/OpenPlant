//! Relation painting: routes, markers, labels.

use super::*;
use crate::model::*;
use crate::theme::{BLUE, PAPER, c, ca};
use gpui_kit::*;

/// A line exactly as PlantUML drew it.
#[allow(clippy::too_many_arguments)]
fn paint_drawn(
    r: &Relation,
    d: &DrawnLink,
    pts: &[(f32, f32)],
    xf: &Xf,
    selected: bool,
    editing: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let at = |pts: &[(f32, f32)]| -> Vec<Point<Pixels>> {
        pts.iter().map(|(x, y)| xf.p(*x, *y)).collect()
    };
    let k = xf.k;
    let color = if selected { c(BLUE) } else { c(d.color) };
    let sw = (d.width + if selected { 1.0 } else { 0.0 }) * k.max(0.5);
    let dash = d.dash.map(|(on, off)| (on * k, off * k));
    stroke_path(window, &at(pts), sw, color, dash, false);
    for (head, fill) in &d.heads {
        let head = at(head);
        if fill.is_some() {
            fill_path(window, &head, color);
        }
        stroke_path(window, &head, sw, color, None, true);
    }
    // While the label is edited, the input stands in for its lines.
    let label = r.label.as_deref().filter(|_| editing);
    let hidden = label.map_or(0, |l| l.split("\\n").count());
    for ((x, y), size, text) in d.texts.iter().skip(hidden) {
        let fs = size * k;
        let (x, y) = (xf.sx(*x), xf.sy(*y) - fs * 0.95);
        text_line(
            window, cx, text, x, y, fs, c(0x000000), LABEL_FONT, false, TAlign::Left,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_relation(
    r: &Relation,
    route: &Route,
    xf: &Xf,
    selected: bool,
    editing: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(d) = &route.drawn {
        return paint_drawn(r, d, &route.pts, xf, selected, editing, window, cx);
    }
    let pts: Vec<Point<Pixels>> = route.pts.iter().map(|(x, y)| xf.p(*x, *y)).collect();
    let k = xf.k;
    let color = if selected { c(BLUE) } else { c(EDGE) };
    let sw = (if selected { 2.0 } else { 1.0 }) * k.max(0.5);
    let dash = r.kind.is_dashed().then_some((7.0 * k, 7.0 * k));
    stroke_path(window, &pts, sw, color, dash, false);
    let n = pts.len();
    let (tip, prev) = (route.pts[n - 1], route.pts[n - 2]);
    let (dx, dy) = (tip.0 - prev.0, tip.1 - prev.1);
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let at =
        |back: f32, side: f32| xf.p(tip.0 - ux * back + nx * side, tip.1 - uy * back + ny * side);
    use RelationKind::*;
    match r.kind {
        Generalization | Realization => {
            let tri = [at(0.0, 0.0), at(18.0, 6.0), at(18.0, -6.0)];
            fill_path(window, &tri, c(PAPER));
            stroke_path(window, &tri, sw, color, None, true);
        }
        Aggregation | Composition => {
            // The diamond sits at the whole: the `from` end, as in `A o-- B`.
            let (a, b) = (route.pts[0], route.pts[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt().max(0.001);
            let (ux, uy) = (dx / len, dy / len);
            let at = |d: f32, side: f32| {
                xf.p(a.0 + ux * d - uy * side, a.1 + uy * d + ux * side)
            };
            let dia = [at(0.0, 0.0), at(6.0, 4.0), at(12.0, 0.0), at(6.0, -4.0)];
            fill_path(
                window,
                &dia,
                if r.kind == Composition {
                    color
                } else {
                    c(PAPER)
                },
            );
            stroke_path(window, &dia, sw, color, None, true);
        }
        Association | Link | FreeLine | NoteLink => {}
        _ => {
            let tip = [at(0.0, 0.0), at(9.0, 4.0), at(5.0, 0.0), at(9.0, -4.0)];
            fill_path(window, &tip, color);
        }
    }
    for (m, at_end) in [(&r.from_mult, false), (&r.to_mult, true)] {
        if let Some(m) = m {
            let (x, y) = route.end_label(at_end);
            let fs = 13.0 * k;
            text_line(
                window,
                cx,
                m,
                xf.sx(x),
                xf.sy(y) - fs * 0.6,
                fs,
                c(0x333333),
                LABEL_FONT,
                false,
                TAlign::Center,
            );
        }
    }
    if let Some(label) = r.label.as_deref().filter(|_| !editing) {
        let label = label.replace("<<", "«").replace(">>", "»");
        let fs = 13.0 * k;
        let lx = xf.sx(route.label.0);
        let ly = xf.sy(route.label.1) - 6.0 * k - fs * 0.95;
        let wguess = label.chars().count() as f32 * fs * 0.55;
        window.paint_quad(fill(
            Bounds::new(
                point(px(lx - wguess / 2.0 - 2.0), px(ly)),
                size(px(wguess + 4.0), px(fs * 1.2)),
            ),
            ca(PAPER, 0.85),
        ));
        text_line(
            window,
            cx,
            &label,
            lx,
            ly,
            fs,
            c(0x333333),
            LABEL_FONT,
            false,
            TAlign::Center,
        );
    }
}
