//! The app's own controls. They take their tint from the lights they change.

use std::f32::consts::{PI, TAU};

use aura::effects::{Colors, Palette, SIZES};
use aura::pattern::Live;
use aura::protocol::Rgb;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, EventFilter, Key, Mesh, Rect, Response, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use crate::marks::LookIcon;
use crate::theme::{self, INK, SUBTLE, blend, fade, white};

pub fn color32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: f32) {
    if response.has_focus() {
        let stroke = Stroke::new(2.0, Color32::from_rgb(148, 205, 255));
        ui.painter()
            .rect_stroke(rect.expand(2.0), radius + 2.0, stroke, StrokeKind::Outside);
    }
}

/// A rounded button that stays lit while it is selected.
pub fn pill(ui: &mut Ui, label: &str, selected: bool, tint: Color32) -> Response {
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::body(13.5), INK);
    let size = vec2(text.size().x + 26.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
    let on = ui
        .ctx()
        .animate_bool_with_time(response.id.with("on"), selected, 0.26);
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.18);
    let press = if response.is_pointer_button_down_on() {
        1.0
    } else {
        0.0
    };
    let shape = rect.shrink(press);
    let glass = Color32::from_rgba_unmultiplied(9, 16, 30, 190);
    ui.painter().rect_filled(shape, 15.0, glass);
    let fill = blend(white(8 + (hover * 14.0) as u8), fade(tint, 0.24), on);
    let edge = blend(theme::edge(), fade(tint, 0.9), on);
    ui.painter().rect(
        shape,
        15.0,
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let color = blend(blend(SUBTLE, INK, hover), INK, on);
    ui.painter()
        .galley_with_override_text_color(shape.center() - text.size() / 2.0, text, color);
    focus_ring(ui, &response, rect, 15.0);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// An effect, shown as the row of LEDs it would light.
pub fn tile(
    ui: &mut Ui,
    size: egui::Vec2,
    power: bool,
    icon: LookIcon,
    selected: bool,
    tint: Color32,
    leds: impl FnOnce(bool) -> Vec<Rgb>,
) -> Response {
    let label = icon.label();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let active = response.hovered() || response.has_focus();
    let on = ui
        .ctx()
        .animate_bool_with_time(response.id.with("on"), selected, 0.26);
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), active, 0.2);
    let rise = theme::ease_out(hover) * 2.0;
    let shape = rect.translate(vec2(0.0, -rise));

    let painter = ui.painter();
    let fill = blend(white(10 + (hover * 13.0) as u8), fade(tint, 0.15), on);
    let edge = blend(white(21 + (hover * 38.0) as u8), fade(tint, 0.9), on);
    painter.rect(shape, 10., fill, Stroke::new(1., edge), StrokeKind::Inside);
    let label_ink = if power {
        Color32::from_rgb(221, 224, 237)
    } else {
        SUBTLE
    };
    let text = painter.layout_no_wrap(
        label.to_string(),
        theme::body(if size.x < 216. { 13. } else { 14. }),
        blend(label_ink, INK, on.max(hover)),
    );
    let padding = if size.x < 210. { 9. } else { 13. };
    let show_detail = size.y >= 66. && size.x >= 233.;
    let start = shape.left_center() + vec2(padding, if show_detail { -11. } else { 0. });
    icon.paint(
        painter,
        start + vec2(9., 0.),
        tint,
        if power {
            0.86 + 0.14 * on.max(hover)
        } else {
            0.35 + 0.55 * hover
        },
    );
    let max_width = (size.x - padding * 2. - 26. - text.size().x - 10.).max(20.);
    let width = (size.x * 0.26).min(max_width).min(105.);
    let strip = Rect::from_center_size(
        pos2(shape.right() - padding - width * 0.5, start.y),
        vec2(width, if size.x > 260. { 6. } else { 5. }),
    );
    let strength = if power {
        0.76 + 0.24 * hover.max(on)
    } else {
        0.12 + 0.6 * hover
    };
    light(painter, strip, &leds(selected || active), strength);
    painter.galley(start + vec2(26., -text.size().y * 0.5), text, INK);
    focus_ring(ui, &response, shape, 10.);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if show_detail {
        painter.text(
            shape.left_center() + vec2(padding, 13.),
            Align2::LEFT_CENTER,
            icon.detail(),
            theme::body(12.5),
            SUBTLE,
        );
        response
    } else {
        response.on_hover_text(icon.detail())
    }
}

/// A labelled slider with a glass knob that swells while it is dragged.
pub fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut u16,
    range: std::ops::RangeInclusive<u16>,
    suffix: &str,
    tint: Color32,
) {
    let size = vec2(ui.available_width(), 40.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let rail = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - 12.0),
        pos2(rect.right(), rect.bottom() - 8.0),
    );
    // A curve gives low values more room, because small steps matter most there.
    slide(ui, response, rail, label, value, range, 0.5, tint);

    let top = rect.top() + 9.0;
    let font = theme::body(13.5);
    ui.painter().text(
        pos2(rect.left(), top),
        Align2::LEFT_CENTER,
        label,
        font.clone(),
        INK,
    );
    ui.painter().text(
        pos2(rect.right(), top),
        Align2::RIGHT_CENTER,
        format!("{value}{suffix}"),
        font,
        tint,
    );
}

/// The rail and glass knob shared by every slider. `curve` below 1 stretches low values.
#[expect(clippy::too_many_arguments)]
pub fn slide(
    ui: &mut Ui,
    mut response: Response,
    rail: Rect,
    label: &str,
    value: &mut u16,
    range: std::ops::RangeInclusive<u16>,
    curve: f32,
    tint: Color32,
) {
    let (low, high) = (f32::from(*range.start()), f32::from(*range.end()));
    let place = |v: f32| ((v - low) / (high - low)).max(0.0).powf(curve);
    let before = *value;
    if let Some(pointer) = response.interact_pointer_pos() {
        let t = ((pointer.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
        *value = (low + t.powf(1.0 / curve) * (high - low)).round() as u16;
        response.request_focus();
    }
    if response.has_focus() {
        let filter = EventFilter {
            horizontal_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
        let (less, more) = ui.input(|i| {
            (
                i.num_presses(Key::ArrowLeft) as u16,
                i.num_presses(Key::ArrowRight) as u16,
            )
        });
        *value = value
            .saturating_sub(less)
            .saturating_add(more)
            .clamp(*range.start(), *range.end());
    }
    if *value != before {
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::slider(true, f64::from(*value), label));

    let painter = ui.painter();
    let x = rail.left() + place(f32::from(*value)) * rail.width();
    painter.rect_filled(rail, 2.0, white(38));
    let filled = Rect::from_min_max(rail.min, pos2(x, rail.bottom()));
    painter.rect_filled(filled, 2.0, tint);

    let held = ui
        .ctx()
        .animate_bool_with_time(response.id.with("held"), response.dragged(), 0.3);
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.18);
    let swell = theme::spring(held).max(0.0);
    let radius = 7. + hover + 2. * swell;
    let knob = Rect::from_center_size(pos2(x, rail.center().y), vec2(radius, radius) * 2.);
    painter.circle_filled(knob.center(), radius + 3., fade(tint, 0.12 + held * 0.15));
    painter.circle_filled(knob.center(), radius, blend(INK, tint, 0.18));
    if response.has_focus() && !response.dragged() {
        let ring = Stroke::new(1.5, theme::GOLD);
        painter.rect_stroke(knob.expand(3.0), radius + 3.0, ring, StrokeKind::Outside);
    }
    response.on_hover_cursor(CursorIcon::PointingHand);
}

/// Presets and saved colours use the same size, selection and focus feedback.
pub fn swatch(ui: &mut Ui, name: &str, color: Color32, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 32.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.16);
    let on = ui
        .ctx()
        .animate_bool_with_time(response.id.with("on"), selected, 0.3);
    let center = rect.center();
    let radius = 10.0 + 1.2 * hover;
    ui.painter()
        .circle_filled(center, radius + 3.0, fade(color, 0.2 * hover.max(on)));
    ui.painter().circle_filled(center, radius, color);
    ui.painter()
        .circle_stroke(center, radius - 0.8, Stroke::new(1.6, white(75)));
    ui.painter()
        .circle_filled(center - vec2(3., 4.), 2.4, white(((1. - on) * 82.) as u8));
    if on > 0.0 {
        let ring = Stroke::new(1.5, fade(INK, on));
        ui.painter()
            .circle_stroke(center, 9.0 + 5.0 * theme::spring(on), ring);
        tick(
            ui.painter(),
            center,
            fade(
                if color.g() > 120 {
                    theme::BACKGROUND
                } else {
                    INK
                },
                on,
            ),
        );
    }
    focus_ring(ui, &response, rect, 5.);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Fades from `top` to `bottom`.
pub fn shade(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    ui.painter().add(mesh);
}

/// A name with its value at the right.
pub fn row(ui: &mut Ui, name: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(name).font(theme::body(13.5)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let value = egui::RichText::new(value).color(color);
            ui.label(value.font(theme::body(13.0)));
        });
    });
}

pub fn heading(ui: &mut Ui, text: &str, note: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(text).font(theme::title(21.)).color(INK));
        if !note.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(note)
                        .font(theme::body(12.5))
                        .color(SUBTLE),
                );
            });
        }
    });
}

/// Groups controls on a glass panel as wide as the page.
pub fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(theme::card())
        .stroke(Stroke::new(1.0, theme::edge()))
        .corner_radius(16)
        .inner_margin(egui::Margin::symmetric(16, 13))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

/// Light from a row of LEDs, mixed where they meet and glowing past its edges.
pub fn light(painter: &egui::Painter, rect: Rect, leds: &[Rgb], strength: f32) {
    const ROWS: [f32; 11] = [-3.2, -2.2, -1.4, -0.8, -0.35, 0.0, 0.35, 0.8, 1.4, 2.2, 3.2];
    let height = rect.height();
    painter.rect_filled(rect, height / 2.0, white(13));
    if leds.iter().all(|led| *led == Rgb(0, 0, 0)) {
        return;
    }
    let count = leds.len() as f32;
    // Past the ends, so that the glow can fade out there.
    let spill = height * 1.6;
    // Tiny gallery strips can all be visible at once. Sample those about
    // every three pixels and keep full detail for the larger previews.
    let columns = if rect.width() <= 105. {
        ((rect.width() + 2. * spill) / 3.).ceil().clamp(20., 36.) as usize
    } else {
        (leds.len() * 3).clamp(36, 160)
    };
    let mut mesh = Mesh::default();
    mesh.vertices.reserve((columns + 1) * ROWS.len());
    mesh.indices.reserve(columns * (ROWS.len() - 1) * 6);
    let profile = ROWS.map(|row| {
        let core = (-(row / 0.42).powi(2) / 2.0).exp();
        let haze = 0.2 * (-(row / 1.25).powi(2) / 2.0).exp() - 0.008;
        (
            rect.center().y + row * height,
            0.82 * core + haze.max(0.),
            0.13 * core,
        )
    });
    for column in 0..=columns {
        let along = column as f32 / columns as f32;
        let x = rect.left() - spill + along * (rect.width() + 2.0 * spill);
        let at = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) * count - 0.5;
        // Each LED spreads a little over its neighbours.
        let (mut sum, mut total) = ([0.0; 3], 0.0);
        for i in (at as i32 - 2).max(0)..=(at as i32 + 3).min(leds.len() as i32 - 1) {
            let weight = (-((i as f32 - at) / 0.62).powi(2) / 2.0).exp();
            let Rgb(r, g, b) = leds[i as usize];
            for (s, v) in sum.iter_mut().zip([r, g, b]) {
                *s += f32::from(v) * weight;
            }
            total += weight;
        }
        let inside = (x - rect.left()).min(rect.right() - x);
        let end = ((inside + spill) / (spill + height)).clamp(0.0, 1.0);
        let end = end * end * (3.0 - 2.0 * end);
        let bright = sum.iter().fold(0.0f32, |a, &b| a.max(b));
        let level = strength * end / total;
        for (y, glow, white) in profile {
            // The middle turns slightly white, like a light seen through frosted plastic.
            let [r, g, b] = sum.map(|v| {
                let lit = v * glow + bright * white;
                (lit * level).clamp(0.0, 255.0) as u8
            });
            // Without alpha, light adds to what is behind it.
            let color = Color32::from_rgba_premultiplied(r, g, b, 0);
            mesh.colored_vertex(pos2(x, y), color);
        }
    }
    let rows = ROWS.len() as u32;
    for column in 0..columns as u32 {
        for row in 0..rows - 1 {
            let i = column * rows + row;
            mesh.add_triangle(i, i + 1, i + rows);
            mesh.add_triangle(i + 1, i + rows, i + rows + 1);
        }
    }
    painter.add(mesh);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Power,
    Sun,
    Settings,
    Close,
}

pub fn icon(painter: &egui::Painter, center: egui::Pos2, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let at = |x: f32, y: f32| center + vec2(x, y);
    let arc = |radius: f32, from: f32, to: f32| {
        let points = (0..=24).map(|i| {
            let angle = from + (to - from) * i as f32 / 24.0;
            center + radius * vec2(angle.cos(), angle.sin())
        });
        painter.line(points.collect(), stroke);
    };
    match icon {
        Icon::Power => {
            arc(7.0, -PI / 2.0 + 0.7, 1.5 * PI - 0.7);
            painter.line_segment([at(0.0, -8.5), at(0.0, -1.0)], stroke);
        }
        Icon::Sun => {
            arc(3.4, 0.0, TAU);
            for i in 0..8 {
                let ray = egui::Vec2::angled(i as f32 * TAU / 8.0);
                painter.line_segment([center + 6.0 * ray, center + 7.8 * ray], stroke);
            }
        }
        Icon::Settings => {
            for (y, knob) in [(-3.8, 2.6), (3.8, -2.6)] {
                painter.line_segment([at(-7.5, y), at(knob - 2.2, y)], stroke);
                painter.line_segment([at(knob + 2.2, y), at(7.5, y)], stroke);
                painter.circle_stroke(at(knob, y), 2.2, stroke);
            }
        }
        Icon::Close => {
            painter.line_segment([at(-5.0, -5.0), at(5.0, 5.0)], stroke);
            painter.line_segment([at(5.0, -5.0), at(-5.0, 5.0)], stroke);
        }
    }
}

/// A round glass button with an icon.
pub fn round(ui: &mut Ui, rect: Rect, what: Icon, name: &str, on: bool, tint: Color32) -> Response {
    let id = ui.scope_id().with(("round", name));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    let on = ui.ctx().animate_bool_with_time(id.with("on"), on, 0.26);
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), response.hovered(), 0.18);
    let radius = rect.width() / 2.0;
    let center = rect.center();
    let painter = ui.painter();
    painter.circle_filled(center, radius + 5.0, fade(tint, 0.10 * on));
    painter.circle_filled(
        center,
        radius,
        Color32::from_rgba_unmultiplied(9, 14, 24, 205),
    );
    let fill = blend(white(6 + (hover * 16.0) as u8), fade(tint, 0.24), on);
    let edge = Stroke::new(1.0 + 0.4 * on, blend(theme::edge(), fade(tint, 0.95), on));
    painter.circle(center, radius - 0.5, fill, edge);
    icon(painter, center, what, blend(SUBTLE, INK, hover.max(on)));
    focus_ring(ui, &response, rect, radius);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
}

/// One choice out of a few. The highlight glides to what is picked.
pub fn tabs(ui: &mut Ui, labels: &[&str], selected: usize, tint: Color32) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    ui.painter().rect(
        rect,
        11.,
        white(9),
        Stroke::new(1., theme::edge()),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(3.);
    let width = inner.width() / labels.len() as f32;
    let place = |at: f32| {
        Rect::from_min_size(
            inner.min + vec2(at * width, 0.0),
            vec2(width, inner.height()),
        )
    };
    let id = ui.scope_id().with("tabs");
    let at = ui.ctx().animate_value_with_time(id, selected as f32, 0.2);
    let selected_rect = place(at);
    ui.painter().rect(
        selected_rect,
        8.,
        fade(tint, 0.16),
        Stroke::new(1., fade(tint, 0.32)),
        StrokeKind::Inside,
    );
    let mut picked = None;
    for (i, label) in labels.iter().enumerate() {
        let rect = place(i as f32);
        let response = ui.interact(rect, id.with(i), Sense::click());
        let on = i == selected;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *label));
        let color = if on {
            tint
        } else if response.hovered() {
            INK
        } else {
            SUBTLE
        };
        let text = ui
            .painter()
            .layout_no_wrap(label.to_string(), theme::body(13.5), color);
        let x = rect.center().x - (text.size().x + 23.) * 0.5;
        let center = pos2(x + 8., rect.center().y);
        zone_icon(ui.painter(), center, i, color);
        ui.painter()
            .galley(pos2(x + 23., center.y - text.size().y * 0.5), text, color);
        focus_ring(ui, &response, rect.shrink(3.), 6.);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            picked = Some(i);
        }
    }
    picked
}

fn tick(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    p.line(
        vec![c + vec2(-4., 0.), c + vec2(-1., 3.), c + vec2(4., -3.)],
        Stroke::new(1.8, ink),
    );
}

pub fn zone_icon(p: &egui::Painter, c: egui::Pos2, i: usize, ink: Color32) {
    let pen = Stroke::new(1.3, ink);
    let at = |x, y| c + vec2(x, y);
    match i {
        0 => {
            for x in [-4., 4.] {
                for y in [-4., 4.] {
                    p.rect_stroke(
                        Rect::from_center_size(at(x, y), vec2(5., 5.)),
                        1.,
                        pen,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        1 => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(10., 10.)),
                2.,
                pen,
                StrokeKind::Middle,
            );
            p.rect_filled(Rect::from_center_size(c, vec2(4., 4.)), 1., ink);
            for t in [-2., 2.] {
                for s in [-1., 1.] {
                    p.line_segment([at(t, 5. * s), at(t, 7. * s)], pen);
                    p.line_segment([at(5. * s, t), at(7. * s, t)], pen);
                }
            }
        }
        _ => {
            p.circle_stroke(c, 7., pen);
            for i in 0..4 {
                let a = egui::Vec2::angled(i as f32 * TAU / 4.);
                p.line(
                    vec![c + a * 1.5, c + a * 3. + a.rot90() * 1.5, c + a * 5.],
                    pen,
                );
            }
        }
    }
}

pub fn group(ui: &mut Ui, live: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
    let p = ui.painter();
    let left = p.text(
        r.left_center() + vec2(0., 2.),
        Align2::LEFT_CENTER,
        if live { "Live" } else { "Built in" },
        theme::title(21.),
        INK,
    );
    let right = p.text(
        r.right_center(),
        Align2::RIGHT_CENTER,
        if live {
            "PC  ·  Low CPU use"
        } else {
            "Motherboard  ·  No CPU use"
        },
        theme::body(12.5),
        SUBTLE,
    );
    p.hline(
        (left.right() + 12.)..=(right.left() - 12.),
        r.center().y,
        Stroke::new(1., white(24)),
    );
}

/// The colours an effect uses: the user's own, or a ready-made set.
pub fn palettes(ui: &mut Ui, live: &mut Live, first: Rgb, tint: Color32) -> bool {
    let current = live.palette();
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.), Sense::hover());
    let write = |spot: egui::Pos2, align, text: &str, color| {
        ui.painter()
            .text(spot, align, text, theme::body(14.), color);
    };
    write(row.left_center(), Align2::LEFT_CENTER, "Colours", INK);
    let name = current.map_or("", Palette::label);
    write(row.right_center(), Align2::RIGHT_CENTER, name, tint);

    let mut picked = false;
    let gap = 6.;
    let count = Palette::ALL.len() as f32;
    let width = (ui.available_width() - gap * (count - 1.)) / count;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for palette in Palette::ALL {
            let colors = Colors {
                palette,
                ..live.colors(first)
            };
            if palette_chip(ui, colors, current == Some(palette), width).clicked() {
                // Its designed colours stay "unset", so that Reset can tell.
                let designed = live.pattern.is_some_and(|p| p.palette() == palette);
                live.style.palette = (!designed).then_some(palette);
                picked = true;
            }
        }
    });
    picked
}

fn palette_chip(ui: &mut Ui, colors: Colors, selected: bool, width: f32) -> Response {
    let name = colors.palette.label();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
    let id = response.id;
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), response.hovered(), 0.16);
    let on = ui
        .ctx()
        .animate_bool_with_time(id.with("on"), selected, 0.26);
    let bar = rect.shrink2(vec2(3., 8. - 1.5 * hover.max(on)));
    // The user's colours meet in the middle of the range. Others show all of it.
    let range = if colors.palette == Palette::Mine {
        0.5
    } else {
        0.86
    };
    let steps = 16;
    let radius = bar.height() * 0.5;
    let at = |i: usize| color32(colors.at(range * i as f64 / steps as f64));
    let painter = ui.painter();
    painter.circle_filled(bar.left_center() + vec2(radius, 0.), radius, at(0));
    painter.circle_filled(bar.right_center() - vec2(radius, 0.), radius, at(steps));
    let mut mesh = Mesh::default();
    for i in 0..=steps {
        let x = bar.left() + radius + (bar.width() - 2. * radius) * i as f32 / steps as f32;
        mesh.colored_vertex(pos2(x, bar.top()), at(i));
        mesh.colored_vertex(pos2(x, bar.bottom()), at(i));
        if i > 0 {
            let k = 2 * i as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    painter.add(mesh);
    if on > 0. {
        let ring = Stroke::new(1.6, fade(INK, on));
        let around = bar.expand(2.5);
        painter.rect_stroke(around, around.height() * 0.5, ring, StrokeKind::Inside);
    }
    focus_ring(ui, &response, rect, 8.);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
}

/// The adjustment that suits the effect, such as the length of a tail.
pub fn size(ui: &mut Ui, label: &str, value: &mut u16, tint: Color32) {
    compact_slider(ui, label, value, SIZES, tint, |p, c, value| {
        // Two ends that move apart.
        let reach = 2.5 + 4.5 * (f32::from(value) / f32::from(*SIZES.end())).sqrt();
        p.hline((c.x - reach)..=(c.x + reach), c.y, Stroke::new(1.6, tint));
        for x in [-reach, reach] {
            p.vline(c.x + x, (c.y - 4.)..=(c.y + 4.), Stroke::new(1.5, SUBTLE));
        }
    });
}

/// Keep the speed and palette controls together in a compact row.
pub fn speed(ui: &mut Ui, value: &mut u16, tint: Color32) {
    compact_slider(ui, "Speed", value, 10..=400, tint, |p, c, value| {
        let pen = Stroke::new(1.5, SUBTLE);
        let arc = (0..=24)
            .map(|i| c + egui::Vec2::angled(PI * (0.8 + i as f32 * 1.4 / 24.)) * 7.)
            .collect();
        p.line(arc, pen);
        let position = (f32::from(value).clamp(10., 400.) - 10.) / 390.;
        let needle = egui::Vec2::angled(PI * (0.8 + 1.4 * position.sqrt()));
        p.line_segment([c, c + needle * 5.], Stroke::new(1.6, tint));
        p.circle_filled(c, 1.4, SUBTLE);
    });
}

fn compact_slider(
    ui: &mut Ui,
    label: &str,
    value: &mut u16,
    range: std::ops::RangeInclusive<u16>,
    tint: Color32,
    icon: impl FnOnce(&egui::Painter, egui::Pos2, u16),
) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
    let p = ui.painter();
    icon(p, row.left_center() + vec2(11., 0.), *value);
    p.text(
        row.left_center() + vec2(27., 0.),
        Align2::LEFT_CENTER,
        label,
        theme::body(14.),
        INK,
    );
    let rail = Rect::from_min_max(
        row.left_center() + vec2(92., -2.),
        row.right_center() - vec2(62., -2.),
    );
    let response = ui.interact(
        rail.expand2(vec2(10., 12.)),
        ui.scope_id().with(label),
        Sense::click_and_drag(),
    );
    slide(ui, response, rail, label, value, range, 0.5, tint);
    ui.painter().text(
        row.right_center(),
        Align2::RIGHT_CENTER,
        format!("{value}%"),
        theme::body(13.5),
        tint,
    );
}

/// Swatch and colour code open an inline editor, keeping the scene in view.
pub fn colour_button(ui: &mut Ui, colour: Rgb, open: bool, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.), Sense::click());
    let Rgb(r, g, b) = colour;
    let code = format!("#{r:02X}{g:02X}{b:02X}");
    response.widget_info(|| {
        WidgetInfo::selected(Role::Button, true, open, format!("Edit colour {code}"))
    });
    let paint = ui.painter();
    paint.rect(
        rect,
        8.,
        white(if response.hovered() { 20 } else { 8 }),
        Stroke::new(1., theme::edge()),
        StrokeKind::Inside,
    );
    paint.rect_filled(
        Rect::from_center_size(rect.left_center() + vec2(16., 0.), vec2(18., 18.)),
        5.,
        color32(colour),
    );
    if width > 100. {
        paint.text(
            rect.left_center() + vec2(33., 0.),
            Align2::LEFT_CENTER,
            code,
            theme::body(13.),
            INK,
        );
    }
    let c = rect.right_center() - vec2(13., 0.);
    let dy = if open { -1.5 } else { 1.5 };
    paint.line(
        vec![c - vec2(3., dy), c + vec2(0., dy), c + vec2(3., -dy)],
        Stroke::new(1.5, SUBTLE),
    );
    focus_ring(ui, &response, rect, 8.);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if open {
            "Close colour editor"
        } else {
            "Pick any colour"
        })
}

fn spectrum(h: f32, s: f32, v: f32) -> Rgb {
    let [r, g, b] = egui::ecolor::rgb_from_hsv((h, s, v)).map(|k| (k * 255.).round() as u8);
    Rgb(r, g, b)
}

fn hex(Rgb(r, g, b): Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A filled spot recalls a colour. Editing the palette never applies a look.
pub fn saved_spot(ui: &mut Ui, index: usize, slot: &mut Option<Rgb>, current: &mut Rgb) -> bool {
    let n = index + 1;
    let Some(saved) = *slot else {
        let (r, response) = ui.allocate_exact_size(vec2(28., 32.), Sense::click());
        let hint = format!("Save {} in spot {n}", hex(*current));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &hint));
        let c = r.center();
        let tint = blend(color32(*current), INK, 0.46);
        let hot = response.hovered() || response.has_focus();
        let edge = if hot { tint } else { white(60) };
        ui.painter().circle(
            c,
            10.,
            if hot { fade(tint, 0.2) } else { white(7) },
            Stroke::new(1., edge),
        );
        let pen = Stroke::new(1.3, if hot { INK } else { SUBTLE });
        for axis in [vec2(3.2, 0.), vec2(0., 3.2)] {
            ui.painter().line_segment([c - axis, c + axis], pen);
        }
        focus_ring(ui, &response, r, 5.);
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(hint)
            .clicked()
        {
            *slot = Some(*current);
        }
        return false;
    };
    let name = format!("Saved colour {n}, {}", hex(saved));
    let response = swatch(ui, &name, color32(saved), saved == *current);
    response.context_menu(|ui| {
        if ui
            .button(format!("Replace with {}", hex(*current)))
            .clicked()
        {
            *slot = Some(*current);
            ui.close();
        }
        if ui.button("Remove colour").clicked() {
            *slot = None;
            ui.close();
        }
    });
    let focused = response.has_focus();
    if focused && ui.input(|i| i.key_pressed(Key::Delete)) {
        *slot = None;
    }
    if response
        .on_hover_text(format!("{name}\nRight-click to replace or remove"))
        .clicked()
    {
        if ui.input(|i| i.modifiers.shift) {
            *slot = Some(*current);
        } else {
            *current = saved;
            return true;
        }
    }
    false
}

/// Hue runs around the edge. Saturation is the distance from the white centre.
/// Use full intensity for the wheel so that colours remain visible even at black.
fn colour_wheel(ui: &mut Ui, diameter: f32, h: &mut f32, s: &mut f32, v: &mut f32) {
    let (wheel, disc) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click_and_drag());
    let (track, level) = ui.allocate_exact_size(vec2(18., diameter), Sense::click_and_drag());
    let center = wheel.center();
    let radius = diameter * 0.5 - 4.;
    let rail = track.shrink2(vec2(3., 4.));
    if let Some(pos) = disc.interact_pointer_pos() {
        let offset = pos - center;
        *s = (offset.length() / radius).min(1.);
        if *s > 0. {
            *h = (-offset.angle() / TAU).rem_euclid(1.);
        }
        disc.request_focus();
    }
    if let Some(pos) = level.interact_pointer_pos() {
        *v = ((rail.bottom() - pos.y) / rail.height()).clamp(0., 1.);
        level.request_focus();
    }
    for response in [&disc, &level] {
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            let steps = |a, b| ui.input(|i| i.num_presses(a) as f32 - i.num_presses(b) as f32);
            let dx = steps(Key::ArrowRight, Key::ArrowLeft);
            let dy = steps(Key::ArrowUp, Key::ArrowDown);
            if response.id == disc.id {
                *h = (*h + dx / 360.).rem_euclid(1.);
                *s = (*s + dy / 100.).clamp(0., 1.);
            } else {
                *v = (*v + (dx + dy) / 100.).clamp(0., 1.);
            }
        }
    }
    disc.widget_info(|| {
        WidgetInfo::slider(
            true,
            f64::from(*h * 360.),
            format!(
                "Hue, saturation {:.0}%. Use up and down for saturation",
                *s * 100.
            ),
        )
    });
    level.widget_info(|| WidgetInfo::slider(true, f64::from(*v * 100.), "Colour intensity"));
    let paint = ui.painter();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, Color32::WHITE);
    // Interpolate linearly between white and each pure hue.
    for i in 0..=96 {
        let hue = i as f32 / 96.;
        let ray = egui::Vec2::angled(-hue * TAU);
        let color = color32(spectrum(hue, 1., 1.));
        mesh.colored_vertex(center + ray * radius, color);
        mesh.colored_vertex(center + ray * (radius + 1.), Color32::TRANSPARENT);
        if i > 0 {
            let k = 2 * i - 1;
            mesh.add_triangle(0, k, k + 2);
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 2, k + 3);
        }
    }
    paint.add(mesh);
    shade(ui, rail, color32(spectrum(*h, *s, 1.)), Color32::BLACK);
    paint.rect_stroke(
        rail,
        1.,
        Stroke::new(1., theme::edge()),
        StrokeKind::Outside,
    );
    for point in [
        center + egui::Vec2::angled(-*h * TAU) * radius * *s,
        pos2(rail.center().x, rail.bottom() - *v * rail.height()),
    ] {
        paint.circle_stroke(point, 6., Stroke::new(4., Color32::from_black_alpha(160)));
        paint.circle_stroke(point, 6., Stroke::new(2., INK));
    }
    focus_ring(ui, &disc, wheel, diameter * 0.5);
    focus_ring(ui, &level, rail, 3.);
    disc.on_hover_cursor(CursorIcon::Crosshair)
        .on_hover_text("Hue and saturation");
    level
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Colour intensity");
}

fn hex_field(ui: &mut Ui, colour: &mut Rgb) {
    let id = ui.scope_id().with("hex");
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| hex(*colour));
    ui.horizontal(|ui| {
        let name = ui.label(
            egui::RichText::new("Hex")
                .color(SUBTLE)
                .font(theme::body(13.)),
        );
        let valid = text.trim().parse::<Rgb>().is_ok();
        let response = ui
            .add_sized(
                vec2(ui.available_width(), 28.),
                egui::TextEdit::singleline(&mut text)
                    .id(id)
                    .font(theme::body(14.))
                    .align(Align2::CENTER_CENTER)
                    .text_color(if valid { INK } else { theme::BAD }),
            )
            .labelled_by(name.id);
        if response.changed()
            && let Ok(next) = text.trim().parse::<Rgb>()
        {
            *colour = next;
        }
        if response.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(id));
        }
    });
}

/// Direct numeric entry and a short tinted track for each channel.
fn channel(ui: &mut Ui, name: &str, value: &mut u8, tint: Color32) {
    ui.horizontal(|ui| {
        let label = ui.label(egui::RichText::new(name).color(tint).font(theme::body(14.)));
        let (bounds, response) = ui.allocate_exact_size(
            vec2(ui.available_width() - 56., 26.),
            Sense::click_and_drag(),
        );
        let rail = Rect::from_center_size(bounds.center(), vec2(bounds.width() - 14., 4.));
        let mut number = u16::from(*value);
        slide(ui, response, rail, name, &mut number, 0..=255, 1., tint);
        *value = number as u8;
        ui.add_sized(vec2(46., 26.), egui::DragValue::new(value).range(0..=255))
            .labelled_by(label.id);
    });
}

/// Preserve hue through grey, and saturation through black. Store the cursor
/// separately to avoid rounding the chosen RGB value on every redraw.
pub fn colour_editor(ui: &mut Ui, colour: &mut Rgb) {
    let id = ui.scope_id().with("hsv");
    let Rgb(r, g, b) = *colour;
    let mut hsv = egui::ecolor::hsv_from_rgb([r, g, b].map(|x| f32::from(x) / 255.));
    if let Some((last, position)) = ui.data(|d| d.get_temp::<(Rgb, (f32, f32, f32))>(id))
        && last == *colour
    {
        hsv = position;
    }
    let before = hsv;
    egui::Frame::new()
        .fill(theme::card())
        .stroke(Stroke::new(1., theme::edge()))
        .corner_radius(14)
        .inner_margin(12)
        .show(ui, |ui| {
            let diameter = (ui.available_width() * 0.41).clamp(134., 202.);
            ui.spacing_mut().item_spacing.x = 12.;
            ui.horizontal(|ui| {
                colour_wheel(ui, diameter, &mut hsv.0, &mut hsv.1, &mut hsv.2);
                if before != hsv {
                    *colour = spectrum(hsv.0, hsv.1, hsv.2);
                }
                ui.data_mut(|d| d.insert_temp(id, (*colour, hsv)));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8., (diameter - 110.) / 3.);
                    ui.visuals_mut().widgets.inactive.weak_bg_fill = white(14);
                    ui.visuals_mut().widgets.hovered.weak_bg_fill = white(28);
                    hex_field(ui, colour);
                    channel(ui, "R", &mut colour.0, Color32::from_rgb(255, 132, 132));
                    channel(ui, "G", &mut colour.1, Color32::from_rgb(129, 223, 174));
                    channel(ui, "B", &mut colour.2, Color32::from_rgb(137, 176, 255));
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Pos2, RawInput};

    fn frame(ctx: &Context, events: Vec<Event>, draw: impl FnMut(&mut Ui)) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 300.))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, draw).textures_delta.clear();
    }

    fn pointer(pos: Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]
    }

    #[test]
    fn editor_preserves_the_hue_through_black() {
        let ctx = Context::default();
        let mut colour = Rgb(0, 0, 255);
        let mut draw = |events| {
            frame(&ctx, events, |ui| colour_editor(ui, &mut colour));
            colour
        };
        assert_eq!(draw(vec![]), Rgb(0, 0, 255));
        // Drag the intensity rail past each end.
        let rail = pos2(187., 90.);
        for (y, expected) in [(180., Rgb(0, 0, 0)), (0., Rgb(0, 0, 255))] {
            draw(pointer(rail, true));
            let end = pos2(rail.x, y);
            draw(vec![Event::PointerMoved(end)]);
            assert_eq!(draw(pointer(end, false)), expected);
        }
    }

    #[test]
    fn storing_a_colour_is_local_but_recalling_it_always_counts_as_a_pick() {
        let ctx = Context::default();
        let mut slot = None;
        let mut click = |current: &mut Rgb| {
            let mut picked = false;
            let pos = pos2(14., 16.);
            for events in [vec![], pointer(pos, true), pointer(pos, false)] {
                frame(&ctx, events, |ui| {
                    picked |= saved_spot(ui, 0, &mut slot, current)
                });
            }
            picked
        };
        let blue = Rgb(52, 101, 204);
        let mut colour = blue;
        assert!(!click(&mut colour));
        colour = Rgb(255, 0, 0);
        assert!(click(&mut colour));
        assert_eq!(colour, blue);
        assert!(click(&mut colour));
    }
}
