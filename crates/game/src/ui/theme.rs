//! The look of the menus: transit signage in Barlow, on a dark ground, with
//! the amber of a destination sign for whatever is selected.

use std::sync::Arc;

use egui::style::WidgetVisuals;
use egui::{
    Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, pos2, vec2,
};
use rtd_core::network::Route;

pub const INK: Color32 = Color32::from_rgb(0x0d, 0x12, 0x17);
pub const PANEL: Color32 = Color32::from_rgb(0x16, 0x1d, 0x24);
pub const RAISED: Color32 = Color32::from_rgb(0x21, 0x2b, 0x34);
pub const LINE: Color32 = Color32::from_rgb(0x33, 0x40, 0x4b);
pub const TEXT: Color32 = Color32::from_rgb(0xe9, 0xef, 0xf3);
pub const MUTED: Color32 = Color32::from_rgb(0x95, 0xa5, 0xb2);
pub const AMBER: Color32 = Color32::from_rgb(0xff, 0xb4, 0x2a);
pub const RED: Color32 = Color32::from_rgb(0xe5, 0x4b, 0x4b);
pub const GREEN: Color32 = Color32::from_rgb(0x46, 0xc0, 0x7a);

const CONDENSED: &str = "condensed";
const STRONG: &str = "strong";

/// Paints one line of text which begins at `left` and ends inside `rect`, with
/// an ellipsis when some of the text does not fit.
pub fn line(ui: &Ui, rect: Rect, left: egui::Pos2, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - 8.0 - left.x);
    let galley = ui.painter().layout_job(job);
    let at = left - vec2(0.0, galley.size().y / 2.0);
    ui.painter().with_clip_rect(rect).galley(at, galley, color);
}

pub fn condensed(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(CONDENSED.into()))
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG.into()))
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8], family: FontFamily| {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let fallback = fonts.families[&FontFamily::Proportional].clone();
        let list = fonts.families.entry(family).or_insert(fallback);
        list.insert(0, name.into());
    };
    add(
        "barlow-condensed",
        include_bytes!("../../../../assets/fonts/BarlowCondensed-SemiBold.ttf"),
        FontFamily::Name(CONDENSED.into()),
    );
    add(
        "barlow-semibold",
        include_bytes!("../../../../assets/fonts/Barlow-SemiBold.ttf"),
        FontFamily::Name(STRONG.into()),
    );
    add(
        "barlow",
        include_bytes!("../../../../assets/fonts/Barlow-Medium.ttf"),
        FontFamily::Proportional,
    );
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, body(13.0)),
            (TextStyle::Body, body(16.0)),
            (TextStyle::Button, strong(16.0)),
            (TextStyle::Heading, condensed(34.0)),
            (TextStyle::Monospace, body(14.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 7.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.slider_width = 220.0;
        s.spacing.slider_rail_height = 4.0;
        s.spacing.menu_margin = Margin::same(8);
        s.interaction.selectable_labels = false;
        s.animation_time = 0.12;
        let v = &mut s.visuals;
        v.override_text_color = None;
        v.panel_fill = INK;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(4);
        v.menu_corner_radius = CornerRadius::same(4);
        v.extreme_bg_color = INK;
        v.faint_bg_color = RAISED;
        v.hyperlink_color = AMBER;
        v.selection.bg_fill = AMBER;
        v.selection.stroke = Stroke::new(1.0, INK);
        v.weak_text_color = Some(MUTED);
        v.slider_trailing_fill = true;
        let w = |fill, stroke: Color32, text| WidgetVisuals {
            bg_fill: fill,
            weak_bg_fill: fill,
            bg_stroke: Stroke::new(1.0, stroke),
            corner_radius: CornerRadius::same(3),
            fg_stroke: Stroke::new(1.5, text),
            expansion: 0.0,
        };
        v.widgets.noninteractive = w(PANEL, LINE, TEXT);
        v.widgets.inactive = w(RAISED, RAISED, TEXT);
        v.widgets.hovered = w(LINE, AMBER, Color32::WHITE);
        v.widgets.active = w(LINE, AMBER, AMBER);
        v.widgets.open = w(LINE, LINE, TEXT);
    });
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(condensed(44.0))
            .color(Color32::WHITE),
    );
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(condensed(22.0)).color(TEXT));
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(MUTED)
}

pub fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.label(muted(text).size(14.0));
}

/// Large entry of the title and pause menus.  The bar on the left lights up
/// under the pointer.
pub fn menu_entry(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let size = vec2(ui.available_width().min(420.0), 52.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.to_owned()));
    let lit = enabled && (response.hovered() || response.has_focus());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, lit, ui.style().animation_time);
    let color = if !enabled {
        LINE
    } else if lit {
        AMBER
    } else {
        TEXT
    };
    let bar = Rect::from_min_size(rect.min + vec2(0.0, 8.0), vec2(4.0, rect.height() - 16.0));
    ui.painter().rect_filled(bar, 0.0, AMBER.gamma_multiply(t));
    ui.painter().text(
        rect.left_center() + vec2(18.0 + 6.0 * t, 0.0),
        Align2::LEFT_CENTER,
        label,
        condensed(34.0),
        color,
    );
    response.clicked()
}

/// The one button that moves the player forward.
pub fn primary(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let font = condensed(24.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), INK);
    let size = vec2(galley.size().x + 48.0, 48.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.to_owned()));
    let fill = if !enabled {
        RAISED
    } else if response.hovered() || response.has_focus() {
        Color32::from_rgb(0xff, 0xc9, 0x62)
    } else {
        AMBER
    };
    let text = if enabled { INK } else { MUTED };
    ui.painter().rect_filled(rect, 3.0, fill);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, text);
    response.clicked()
}

pub fn secondary(ui: &mut Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).font(condensed(20.0)))
            .min_size(vec2(0.0, 48.0))
            .fill(RAISED),
    )
    .clicked()
}

/// A row of choices, of which one holds.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    options: impl IntoIterator<Item = (T, impl Into<String>)>,
) -> bool {
    let before = *value;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal_wrapped(|ui| {
            for (option, label) in options {
                let on = *value == option;
                let text = RichText::new(label.into()).font(strong(15.0)).color(if on {
                    INK
                } else {
                    TEXT
                });
                let button = egui::Button::new(text)
                    .fill(if on { AMBER } else { RAISED })
                    .min_size(vec2(56.0, 32.0));
                if ui.add(button).clicked() {
                    *value = option;
                }
            }
        });
    });
    *value != before
}

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(46.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *on);
    let track = LINE.lerp_to_gamma(AMBER, t);
    ui.painter().rect_filled(rect, 12.0, track);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    response
}

/// A labeled line of a form.
pub fn field<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = (ui.available_width() * 0.25).min(230.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(width, 32.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(width);
                ui.label(muted(label));
            },
        );
        add(ui)
    })
    .inner
}

fn color(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The route's name on the route's color, as on RTD's stop signs.
pub fn route_badge(ui: &mut Ui, route: &Route, height: f32) -> Response {
    let font = condensed(height * 0.72);
    let ink = color(route.text_color);
    let galley = ui
        .painter()
        .layout_no_wrap(route.short_name.clone(), font, ink);
    let width = (galley.size().x + height * 0.5).max(height * 1.35);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_badge(ui, rect, route);
    response
}

pub fn paint_badge(ui: &Ui, rect: Rect, route: &Route) {
    let radius = CornerRadius::same((rect.height() * 0.16) as u8);
    ui.painter().rect_filled(rect, radius, color(route.color));
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha(28)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        &route.short_name,
        condensed(rect.height() * 0.72),
        color(route.text_color),
    );
}

/// A number with a caption, for summaries.
pub fn stat(ui: &mut Ui, value: impl Into<String>, caption: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            RichText::new(value)
                .font(condensed(30.0))
                .color(Color32::WHITE),
        );
        ui.label(muted(caption).size(13.0));
    });
}

pub fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(4)
        .inner_margin(Margin::same(18))
}

/// Dark glass for text over the running game.
pub fn glass() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(10, 14, 18, 205))
        .corner_radius(4)
        .inner_margin(Margin::symmetric(14, 10))
}

/// Backdrop of full-screen menus: a dark field with route-colored stripes
/// along the edge, like the band on the side of a bus.
pub fn backdrop(ui: &Ui, rect: Rect) {
    ui.painter().rect_filled(rect, 0.0, INK);
    stripes(ui, rect);
}

pub fn stripes(ui: &Ui, rect: Rect) {
    let p = ui.painter();
    let h = 5.0;
    let y = rect.bottom() - h * 3.0;
    for (i, c) in [
        Color32::from_rgb(0xd8, 0x2f, 0x36),
        Color32::WHITE,
        Color32::from_rgb(0x1f, 0x5f, 0xb4),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + h * i as f32;
        p.rect_filled(
            Rect::from_min_size(pos2(rect.left(), top), Vec2::new(rect.width(), h)),
            0.0,
            c.gamma_multiply(0.85),
        );
    }
}
