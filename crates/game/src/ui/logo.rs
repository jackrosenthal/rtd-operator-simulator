//! The name and the icon of the game, with RTD's logo.

use std::sync::Arc;

use egui::{Color32, ColorImage, Galley, Pos2, Rect, Sense, TextureHandle, Ui, pos2, vec2};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Resolvers, Tree};
use winit::window::Icon;

use super::theme;

const LOGO: &str = include_str!("../../../../assets/liveries/rtd/current-badge.svg");
const ICON: &str = include_str!("../../../../assets/icon.svg");
/// Height of the letters, as a share of the square.
const LETTERS: f32 = 199.43 / 600.0;
const SIZE: f32 = 58.0;
/// Barlow's capitals, in ems.
const CAPITALS: f32 = 0.7;

/// The logo's letters are as tall as the capitals beside them.
pub fn title(ui: &mut Ui, date: &str, color: Color32) {
    let text = "Operator Simulator".to_owned();
    let galley = ui
        .painter()
        .layout_no_wrap(text, theme::condensed(SIZE), Color32::WHITE);
    let row = &galley.rows[0];
    let base = row.pos.y + row.glyphs[0].pos.y;
    let scale = ui.pixels_per_point();
    let capitals = SIZE * CAPITALS;
    let logo = picture(ui, (capitals / LETTERS * scale).round() as u32);
    let size = logo.resolution_vec2() / scale;
    // RTD's brand book keeps text a letter's height away.
    let gap = capitals;
    let whole = vec2(size.x + gap + galley.size().x, size.y);
    let (rect, response) = ui.allocate_exact_size(whole, Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, true, "RTD Operator Simulator")
    });
    let snap = |v: f32| (v * scale).round() / scale;
    let at = pos2(snap(rect.left()), snap(rect.top()));
    let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let place = Rect::from_min_size(at, size);
    ui.painter().image(logo.id(), place, all, Color32::WHITE);
    let left = rect.left() + size.x + gap;
    let foot = rect.center().y + capitals / 2.0;
    let at = pos2(left, foot - base);
    shaded(ui, at, galley, Color32::WHITE, 1.5);
    let date = ui
        .painter()
        .layout_no_wrap(date.to_owned(), theme::body(17.0), color);
    let at = pos2(left + 2.0, rect.bottom() - date.size().y);
    shaded(ui, at, date, color, 1.0);
}

/// Letters over a shadow, which parts them from a bright picture.
fn shaded(ui: &Ui, at: Pos2, text: Arc<Galley>, color: Color32, reach: f32) {
    let dark = theme::INK.gamma_multiply(0.45);
    for by in [vec2(0.0, reach), vec2(reach, reach)] {
        ui.painter()
            .galley_with_override_text_color(at + by, text.clone(), dark);
    }
    ui.painter().galley(at, text, color);
}

/// The window's icon, where the system takes one from the program.
pub fn icon() -> Option<Icon> {
    let map = render(ICON, 256);
    let (width, height) = (map.width(), map.height());
    Icon::from_rgba(map.take_demultiplied(), width, height).ok()
}

fn render(svg: &str, height: u32) -> Pixmap {
    let tree = Tree::from_str(svg, &Options::default(), &Resolvers::default())
        .expect("bundled art is valid");
    let k = height as f32 / tree.size().height();
    let width = (tree.size().width() * k).ceil() as u32;
    let mut map = Pixmap::new(width.max(1), height.max(1)).expect("a logo has a size");
    resvg::render(&tree, Transform::from_scale(k, k), &mut map.as_mut());
    map
}

/// Draws the logo at the pixels of the screen, and again when the scale changes.
fn picture(ui: &Ui, height: u32) -> TextureHandle {
    let id = egui::Id::unique("logo");
    let kept: Option<(u32, TextureHandle)> = ui.data(|d| d.get_temp(id));
    if let Some((h, t)) = kept
        && h == height
    {
        return t;
    }
    let map = render(LOGO, height);
    let size = [map.width() as usize, map.height() as usize];
    let image = ColorImage::from_rgba_premultiplied(size, map.data());
    let t = ui
        .ctx()
        .load_texture("logo", image, egui::TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(id, (height, t.clone())));
    t
}
