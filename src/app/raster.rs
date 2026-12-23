//! plantuml.jar is the only renderer. Its SVG is kept and rasterised at the
//! current zoom x display scale, so the view stays sharp at any zoom:
//! - canvas diagrams: each element is cut out as a sprite and painted at its
//!   shape's position, so it looks like PlantUML yet stays draggable;
//! - text diagrams (sequence, activity, ...): the whole render.

use super::*;
use crate::model::DrawnLink;
use crate::plantuml::generate_keyed;
use crate::plantuml::sequence::Sequence;
use crate::services::renderer::{self, Placed, svg_to_png};
use std::collections::HashMap;
use std::sync::Arc;

/// The latest PlantUML render of one diagram, and its rasters.
pub struct Rendered {
    pub diagram: String,
    /// Whole SVG and its size (text diagrams).
    pub full: Option<(String, (f32, f32))>,
    /// What is where, when it is a sequence diagram.
    pub seq: Option<Sequence>,
    /// Shape id, PlantUML box, standalone SVG (canvas diagrams).
    pub parts: Vec<(String, Placed, String)>,
    /// Relation id, PlantUML's line (canvas diagrams).
    pub links: Vec<(String, DrawnLink)>,
    /// Raster scale of `images` (device pixels per diagram unit).
    pub scale: f32,
    /// Shape id (or "" for the full render) -> raster.
    pub images: HashMap<String, Arc<RenderImage>>,
}

/// Raster scales go in half-octave steps, so zooming re-rasterises rarely.
/// Zoomed out it rasterises small too: a big texture shrunk by the GPU
/// aliases (looks pixelated).
pub fn bucket(s: f32) -> f32 {
    2f32.powf(((s.max(0.25)).log2() * 2.0).ceil() / 2.0).clamp(0.25, 8.0)
}

/// PNG of every svg at `scale`, never above ~32 MP each.
fn rasterise(svgs: Vec<(String, String, f32)>, scale: f32) -> Vec<(String, Vec<u8>)> {
    svgs.into_iter()
        .filter_map(|(key, svg, area)| {
            let s = scale.min((32e6 / area.max(1.0)).sqrt());
            Some((key, svg_to_png(&svg, s).ok()?))
        })
        .collect()
}

impl Rendered {
    fn sources(&self) -> Vec<(String, String, f32)> {
        match &self.full {
            Some((svg, (w, h))) => vec![(String::new(), svg.clone(), w * h)],
            None => self
                .parts
                .iter()
                .map(|(id, p, svg)| (id.clone(), svg.clone(), p.w * p.h))
                .collect(),
        }
    }
}

impl OpenPlant {
    fn swap_images(
        &mut self,
        pngs: Vec<(String, Vec<u8>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> HashMap<String, Arc<RenderImage>> {
        let svg = cx.svg_renderer();
        let images: HashMap<_, _> = pngs
            .into_iter()
            .filter_map(|(k, png)| {
                let im = Image::from_bytes(ImageFormat::Png, png).to_image_data(svg.clone());
                Some((k, im.ok()?))
            })
            .collect();
        // Free the old textures: zooming would otherwise pile them up.
        if let Some(old) = self.live.as_mut() {
            for (_, im) in old.images.drain() {
                cx.drop_image(im, Some(window));
            }
        }
        images
    }

    /// Raster scale the view wants right now.
    fn wanted_scale(&self, window: &Window) -> f32 {
        let zoom = match self.live.as_ref().and_then(|l| l.full.as_ref()) {
            Some((_, (w, h))) => {
                let (_, _, aw, ah) = self.render_bounds.get();
                let fit = (aw / w).min(ah / h);
                self.render_zoom * if fit.is_finite() && fit > 0.0 { fit } else { 1.0 }
            }
            None => self.wb.zoom,
        };
        bucket(zoom * window.scale_factor())
    }

    /// Keeps the PlantUML render in step with the active diagram: called
    /// every frame, renders (debounced) only when the text changes.
    pub fn refresh_live(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // UI tests stay hermetic: no Java process behind their back.
        if cfg!(test) {
            return;
        }
        let (text, keys) = generate_keyed(self.wb.doc());
        if text == self.live_text {
            return self.ensure_raster(window, cx);
        }
        self.live_text = text.clone();
        let Some(jar) = renderer::installed_jar(&self.settings) else {
            self.live_err = Some("PlantUML is not installed.".into());
            return;
        };
        let diagram = self.wb.project.active_diagram_id.clone();
        let text_only = self.wb.doc().source.is_some();
        let relations = self.wb.doc().relations.clone();
        let same = self.live.as_ref().is_some_and(|l| l.diagram == diagram);
        // A diagram switch shows at once; edits wait for a typing pause.
        let delay = if same && !std::mem::take(&mut self.live_now) { 300 } else { 0 };
        let scale = self
            .live
            .as_ref()
            .filter(|_| same)
            .map_or_else(|| bucket(self.wb.zoom * window.scale_factor()), |l| l.scale);
        self.live_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay))
                .await;
            let result = cx
                .background_executor()
                .spawn(async move {
                    let svg = renderer::render_svg(&jar, &text)?;
                    let mut r = Rendered {
                        diagram,
                        full: None,
                        seq: None,
                        parts: vec![],
                        links: vec![],
                        scale,
                        images: HashMap::new(),
                    };
                    if text_only {
                        let tree = resvg::usvg::Tree::from_str(&svg, &Default::default())
                            .map_err(|e| e.to_string())?;
                        let size = (tree.size().width(), tree.size().height());
                        r.seq = Sequence::read(&text, &svg);
                        r.full = Some((svg, size));
                    } else {
                        let by_key: HashMap<&String, &String> =
                            keys.iter().map(|(id, k)| (k, id)).collect();
                        r.links = renderer::drawn_links(&svg, &relations, &keys);
                        r.parts = renderer::sprites(&svg)
                            .into_iter()
                            .filter_map(|(k, p, s)| Some((by_key.get(&k)?.to_string(), p, s)))
                            .collect();
                    }
                    let pngs = rasterise(r.sources(), scale);
                    Ok::<_, String>((r, pngs))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok((mut r, pngs)) => {
                        r.images = this.swap_images(pngs, window, cx);
                        this.adopt(&mut r);
                        this.live = Some(r);
                        this.live_err = None;
                    }
                    Err(e) => this.live_err = Some(e),
                }
                cx.notify();
            });
        }));
    }

    /// Leaf shapes take PlantUML's size, so the sprite is never stretched
    /// and hit testing matches what is drawn; relations take its lines. Not
    /// a user edit: no undo step.
    fn adopt(&mut self, r: &mut Rendered) {
        if r.diagram != self.wb.project.active_diagram_id {
            return;
        }
        let was_clean = !self.is_dirty();
        let doc = self.wb.project.active_mut();
        let containers: HashSet<String> =
            doc.shapes.iter().filter_map(|s| s.parent_id.clone()).collect();
        for (id, p, _) in &r.parts {
            if containers.contains(id) {
                continue;
            }
            if let Some(s) = doc.shapes.iter_mut().find(|s| &s.id == id) {
                s.w = p.w.round().max(20.0);
                s.h = p.h.round().max(20.0);
            }
        }
        let mut links: HashMap<_, _> = std::mem::take(&mut r.links).into_iter().collect();
        for rel in &mut doc.relations {
            rel.drawn = links.remove(&rel.id).map(Arc::new);
        }
        if was_clean {
            self.mark_clean();
        }
    }

    /// Re-rasterises the current render when the zoom asks for another scale.
    fn ensure_raster(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let want = self.wanted_scale(window);
        let Some(live) = &self.live else { return };
        if live.scale == want
            || self.raster_want == want
            || live.diagram != self.wb.project.active_diagram_id
        {
            return;
        }
        self.raster_want = want;
        let (sources, diagram, text) = (live.sources(), live.diagram.clone(), self.live_text.clone());
        self.raster_task = Some(cx.spawn_in(window, async move |this, cx| {
            let pngs = cx
                .background_executor()
                .spawn(async move { rasterise(sources, want) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                // A newer render replaced the one these rasters are for.
                if this.live_text != text
                    || this.live.as_ref().is_none_or(|l| l.diagram != diagram)
                {
                    return;
                }
                let images = this.swap_images(pngs, window, cx);
                if let Some(l) = this.live.as_mut() {
                    l.images = images;
                    l.scale = want;
                }
                this.raster_want = 0.0;
                cx.notify();
            });
        }));
    }

    /// Sprites of the active diagram for the canvas painter.
    pub(crate) fn sprites(&self) -> HashMap<String, Arc<RenderImage>> {
        match &self.live {
            Some(l) if l.diagram == self.wb.project.active_diagram_id && l.full.is_none() => {
                l.images.clone()
            }
            _ => HashMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::bucket;

    #[test]
    fn scales_step_by_half_octaves() {
        assert_eq!(bucket(1.0), 1.0);
        assert_eq!(bucket(2.0), 2.0);
        assert!((bucket(2.1) - 2.828).abs() < 0.01);
        assert_eq!(bucket(0.1), 0.25);
        assert_eq!(bucket(100.0), 8.0);
    }
}
