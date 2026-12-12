//! Hoffy's idle and wave motion (components/hoffy.tsx + app/hoffy.css): the whole mascot bobs 3% up and
//! down over 3.2s, the eyes blink (scaleY to .1 at 95% of 4.6s), and with `wave` the right arm swings
//! about its shoulder over 2.6s. The art is the exported SVG per pose; each frame is the same SVG with the
//! arm angle / eye scale written in, drawn by resvg and cached on quantized values. It is its own entity,
//! so the 40ms ticks repaint only Hoffy, not the whole app.

use gpui::{AnyElement, Context, IntoElement, Render, Window, div, prelude::*, px};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum Motion {
    Idle,
    Wave,
}

pub struct HoffyView {
    face: String,
    pose: String,
    size: f32,
    motion: Motion,
    started: Instant,
}

impl HoffyView {
    pub fn new(face: &str, pose: &str, size: f32, motion: Motion, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(40)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self { face: face.into(), pose: pose.into(), size, motion, started: Instant::now() }
    }
}

fn bez(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    let curve = |a: f32, b: f32, t: f32| 3. * a * t * (1. - t) * (1. - t) + 3. * b * t * t * (1. - t) + t * t * t;
    let mut t = x;
    for _ in 0..8 {
        let dx = curve(x1, x2, t) - x;
        let d = 3. * x1 * (1. - t) * (1. - t) + 6. * (x2 - x1) * t * (1. - t) + 3. * (1. - x2) * t * t;
        if d.abs() < 1e-5 {
            break;
        }
        t = (t - dx / d).clamp(0., 1.);
    }
    curve(y1, y2, t)
}

fn ease(x: f32) -> f32 {
    bez(0.42, 0., 0.58, 1., x)
}

/// `hoffy-bob`: 0 → -3% → 0 over 3.2s, each half eased (fraction of the size).
fn bob(t: f32) -> f32 {
    let p = (t % 3.2) / 3.2;
    -0.03 * if p < 0.5 { ease(p * 2.) } else { ease(2. - p * 2.) }
}

/// `hoffy-blink`: scaleY 1, down to .1 at 95% of 4.6s (from 92%), back to 1 at 100%.
fn blink(t: f32) -> f32 {
    let p = (t % 4.6) / 4.6;
    if p < 0.92 {
        1.
    } else if p < 0.95 {
        1. - 0.9 * ease((p - 0.92) / 0.03)
    } else {
        0.1 + 0.9 * ease((p - 0.95) / 0.05)
    }
}

/// `hoffy-wave`: the right arm's angle (degrees) over 2.6s.
fn wave(t: f32) -> f32 {
    const KEYS: [(f32, f32); 7] = [(0., -145.), (0.1, -116.), (0.2, -152.), (0.3, -116.), (0.4, -152.), (0.46, -145.), (1., -145.)];
    let p = (t % 2.6) / 2.6;
    for w in KEYS.windows(2) {
        if p >= w[0].0 && p <= w[1].0 {
            let k = ease((p - w[0].0) / (w[1].0 - w[0].0));
            return w[0].1 + (w[1].1 - w[0].1) * k;
        }
    }
    -145.
}

fn svg_text(face: &str, pose: &str) -> Option<String> {
    let name = format!("images/hoffy-{face}-{pose}.svg");
    crate::assets::ASSETS.iter().find(|(p, _)| *p == name).map(|(_, b)| String::from_utf8_lossy(b).into_owned())
}

fn picture(face: &str, pose: &str, arm: Option<f32>, eyes: f32, size: f32, scale: f32) -> Option<Arc<gpui::RenderImage>> {
    thread_local! {
        static CACHE: RefCell<HashMap<String, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    let arm = arm.map(|a| (a * 2.).round() / 2.);
    let eyes = (eyes * 20.).round() / 20.;
    let key = format!("{face}|{pose}|{arm:?}|{eyes}|{size}|{scale}");
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(hit);
    }
    let mut svg = svg_text(face, pose)?;
    if let Some(a) = arm {
        let head = "class=\"hb-arm-r\" transform=\"rotate(";
        if let Some(i) = svg.find(head) {
            let from = i + head.len();
            if let Some(len) = svg[from..].find(')') {
                svg.replace_range(from..from + len, &format!("{a}"));
            }
        }
    }
    if eyes < 0.999 {
        // scaleY about the eyes' own centre (transform-box: fill-box): x 200, y from the first eye.
        let cy = svg
            .find("class=\"hb-eyes\"")
            .and_then(|i| svg[i..].find("cy=\"").map(|j| i + j + 4))
            .and_then(|i| svg[i..].split('"').next()?.parse::<f32>().ok())
            .unwrap_or(214.);
        svg = svg.replacen("<g class=\"hb-eyes\">", &format!("<g class=\"hb-eyes\" transform=\"translate(200 {cy}) scale(1 {eyes}) translate(-200 -{cy})\">"), 1);
    }
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
    let px_size = (size * scale).ceil() as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px_size, px_size)?;
    let k = px_size as f32 / 400.;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut pixmap.as_mut());
    let mut data = Vec::with_capacity((px_size * px_size * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        data.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
    }
    let image = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_raw(px_size, px_size, data)?)]));
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 400 {
            c.clear();
        }
        c.insert(key, image.clone());
    });
    Some(image)
}

impl Render for HoffyView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.started.elapsed().as_secs_f32();
        let arm = (self.motion == Motion::Wave).then(|| wave(t));
        let image = picture(&self.face, &self.pose, arm, blink(t), self.size, window.scale_factor());
        let mut el: AnyElement = match image {
            Some(i) => gpui::img(gpui::ImageSource::Render(i)).size(px(self.size)).into_any_element(),
            None => gpui::img(format!("images/hoffy-{}-{}.svg", self.face, self.pose)).size(px(self.size)).into_any_element(),
        };
        // The bob is a translate: the picture moves, the box stays.
        el = div().relative().top(px(bob(t) * self.size)).child(el).into_any_element();
        div().flex_none().size(px(self.size)).child(el)
    }
}
