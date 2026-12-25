//! Settings and drawing the modules have in common.
use super::geometry::{B, Bb};
use super::swing::SwingHand;
use meteor_client::renderer::{Color, Renderer3D, ShapeMode, rgba, with_alpha};
use meteor_client::settings::{ListOf, Setting, SettingColor, SettingGroup, boolean, color, list};
use meteor_client::utils::millis;

/// `BlackOut.COLOR`.
pub const COLOR: &str =
    "Color is the visual perception of different wavelengths of light as hue, saturation, and brightness";
pub const SHAPE: &str = "Which parts of boxes should be rendered.";
pub const HAND: &str = "Which hand should be swung.";

/// `addPauseEat`.
pub fn pause_eat(g: &SettingGroup) -> Setting<bool> {
    g.add(boolean("pause-eat", "Pauses when eating", false))
}

/// A swing that is only shown, and its hand.
pub struct SwingSetting {
    on: Setting<bool>,
    hand: Setting<SwingHand>,
}

impl SwingSetting {
    pub fn new(g: &SettingGroup, [name, description, hand]: [&'static str; 3]) -> Self {
        let on = g.add(boolean(name, description, true));
        let shown = on.clone();
        SwingSetting { hand: g.add(SwingHand::setting(hand, HAND, SwingHand::RealHand).visible(move || shown.get())), on }
    }
    pub fn play(&self, offhand: bool) {
        if self.on.get() {
            super::module::client_swing(self.hand.get(), offhand);
        }
    }
}

/// How a box is drawn.
pub struct BoxStyle {
    shape: Setting<ShapeMode>,
    line: Setting<SettingColor>,
    side: Setting<SettingColor>,
}

impl BoxStyle {
    pub fn new(g: &SettingGroup, [shape, line, side]: [&'static str; 3], [r, gr, b]: [i32; 3], line_alpha: i32) -> Self {
        BoxStyle {
            shape: g.add(ShapeMode::setting(shape, SHAPE, ShapeMode::Both)),
            line: g.add(color(line, COLOR, rgba(r, gr, b, line_alpha))),
            side: g.add(color(side, COLOR, rgba(r, gr, b, 50))),
        }
    }
    /// The three settings under their usual names, in red.
    pub fn red(g: &SettingGroup) -> Self {
        Self::new(g, ["shape-mode", "line-color", "side-color"], [255, 0, 0], 255)
    }
    pub fn draw(&self, r: &mut Renderer3D, [lo, hi]: Bb) {
        r.boxed(lo, hi, self.side.get(), self.line.get(), self.shape.get(), 0);
    }
    pub fn block(&self, r: &mut Renderer3D, pos: B) {
        self.draw(r, super::geometry::block_box(pos, 1.0));
    }
    /// The box with `progress` of its colours' alpha.
    pub fn draw_faded(&self, r: &mut Renderer3D, [lo, hi]: Bb, progress: f64) {
        let fade = |c: Color| with_alpha(c, ((f64::from(c.a) * progress + 0.5).floor() as i32).clamp(0, 255));
        r.boxed(lo, hi, fade(self.side.get()), fade(self.line.get()), self.shape.get(), 0);
    }
}

/// Blocks placed a moment ago, that fade out.
#[derive(Default)]
pub struct Fading(Vec<(B, i64)>);

impl Fading {
    pub fn add(&mut self, pos: B) {
        self.0.push((pos, millis()));
    }
    pub fn update(&mut self) {
        self.0.retain(|r| millis() - r.1 <= 1000);
    }
    /// Draws each with what `alpha` says for its age in milliseconds.
    pub fn draw(&self, r: &mut Renderer3D, style: &BoxStyle, alpha: impl Fn(f64) -> f64) {
        for (pos, since) in &self.0 {
            style.draw_faded(r, super::geometry::block_box(*pos, 1.0), alpha((millis() - since) as f64));
        }
    }
}

pub fn blocks(g: &SettingGroup, name: &'static str, description: &'static str) -> Setting<Vec<String>> {
    g.add(list(ListOf::Block, name, description, &["minecraft:obsidian"]))
}
