//! Phone-sized screens: when the window is narrow the app switches to a
//! one-column layout with a bottom tab bar, bigger touch targets and
//! sheets that slide up from the bottom. Wide windows keep the desktop
//! layout.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Id, Order, Pos2, RichText, Sense, Stroke, Ui, pos2, vec2,
};

use crate::i18n::tr;
use crate::theme;

/// Below this width (in points) the phone layout is used.
const NARROW_WIDTH: f32 = 640.0;

/// The smallest comfortable touch target, in points.
pub const TOUCH: f32 = 44.0;

/// A window lower than this (in points) and wider than it is high is a
/// phone on its side: still a phone, not a small computer.
const LANDSCAPE_HEIGHT: f32 = 500.0;

pub fn is_narrow(context: &egui::Context) -> bool {
    is_narrow_size(context.content_rect().size())
}

/// Whether a window of this size (in points) gets the phone layout: a
/// narrow one, or a phone turned on its side.
pub fn is_narrow_size(size: egui::Vec2) -> bool {
    size.x < NARROW_WIDTH || is_landscape_size(size)
}

/// A phone turned on its side: wide, and too low for a computer's layout.
pub fn is_landscape(context: &egui::Context) -> bool {
    is_landscape_size(context.content_rect().size())
}

fn is_landscape_size(size: egui::Vec2) -> bool {
    size.y < LANDSCAPE_HEIGHT && size.x > size.y
}

/// Bigger text and controls on phones; the desktop sizes otherwise.
/// Only touches the style when the layout changes.
pub fn apply_style(context: &egui::Context) {
    let narrow = is_narrow(context);
    let id = Id::unique("mobile-style");
    if context.data(|data| data.get_temp::<bool>(id)) == Some(narrow) {
        return;
    }
    context.data_mut(|data| data.insert_temp(id, narrow));
    context.all_styles_mut(|style| {
        use egui::{FontFamily, FontId, TextStyle};
        // Sizes in points: small, body and buttons, headings, monospace.
        let [small, body, heading, mono] = if narrow {
            [11.7, 16.25, 23.4, 15.6]
        } else {
            [10.5, 13.5, 19.5, 13.0]
        };
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(small, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(body, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(body, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(heading, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(mono, FontFamily::Monospace),
            ),
        ]
        .into();
        if narrow {
            style.spacing.item_spacing = vec2(10.0, 8.0);
            style.spacing.button_padding = vec2(12.0, 8.0);
            style.spacing.interact_size = vec2(48.0, 36.0);
            style.spacing.combo_height = 400.0;
            // No pointer rests on a list here to bring its scroll bar out:
            // show the handle always, so a list that goes on says so.
            style.spacing.scroll.dormant_handle_opacity = 0.5;
        } else {
            style.spacing.item_spacing = vec2(8.0, 7.0);
            style.spacing.button_padding = vec2(10.0, 5.0);
            style.spacing.interact_size = vec2(40.0, 22.0);
            style.spacing.scroll.dormant_handle_opacity =
                egui::style::ScrollStyle::default().dormant_handle_opacity;
        }
    });
}

/// "‹ Label": back to the previous view. Returns true when tapped.
pub fn back_button(ui: &mut Ui, label: &str) -> bool {
    let accent = theme::palette(ui.ctx()).accent;
    ui.add(
        egui::Button::new(RichText::new(format!("‹ {label}")).color(accent))
            .frame(false)
            .min_size(vec2(TOUCH, TOUCH)),
    )
    .clicked()
}

/// A full-width row button for lists: a title, an optional second line and
/// a chevron. Returns the response for clicks.
pub fn list_row(ui: &mut Ui, title: &str, detail: &str, selected: bool) -> egui::Response {
    let width = ui.available_width();
    let height = if detail.is_empty() { 48.0 } else { 60.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let painter = ui.painter();
    let palette = theme::palette(ui.ctx());
    let fill = if selected || response.is_pointer_button_down_on() {
        palette.hover
    } else {
        palette.raised
    };
    let edge = if selected && !palette.dark {
        Stroke::new(1.5_f32, palette.accent)
    } else {
        palette.edge
    };
    painter.rect(
        rect,
        CornerRadius::same(10),
        fill,
        edge,
        egui::StrokeKind::Inside,
    );
    let text_x = rect.left() + 14.0;
    // Text stops before the chevron, cut with "…" when too long.
    let text_width = rect.width() - 14.0 - 34.0;
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::FontId::proportional(body.size * 0.85);
    let line = |text: &str, font: egui::FontId, colour: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_width);
        ui.painter().layout_job(job)
    };
    if detail.is_empty() {
        let galley = line(title, body, palette.text);
        let at = pos2(text_x, rect.center().y - galley.size().y / 2.0);
        painter.galley(at, galley, palette.text);
    } else {
        let galley = line(title, body, palette.text);
        painter.galley(pos2(text_x, rect.top() + 9.0), galley, palette.text);
        let galley = line(detail, small, palette.text_muted);
        let at = pos2(text_x, rect.bottom() - 9.0 - galley.size().y);
        painter.galley(at, galley, palette.text_muted);
    }
    painter.text(
        pos2(rect.right() - 14.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "›",
        egui::FontId::proportional(22.0),
        palette.text_muted,
    );
    response
}

/// What a sheet reports back.
pub struct Sheet<R> {
    /// The hunter tapped Done or outside the sheet.
    pub closed: bool,
    pub inner: R,
}

/// A sheet sliding up from the bottom over a dimmed screen, with a title
/// and a Done button. Tapping outside it also closes it. On a wide screen
/// it is a dialog in the middle instead.
pub fn sheet<R>(
    context: &egui::Context,
    id: &str,
    title: &str,
    contents: impl FnOnce(&mut Ui) -> R,
) -> Sheet<R> {
    let screen = context.content_rect();
    let palette = theme::palette(context);
    let mut closed = false;
    egui::Area::new(Id::unique(id).with("dim"))
        .order(Order::Middle)
        .fixed_pos(Pos2::ZERO)
        .show(context, |ui| {
            let response = ui.allocate_rect(screen, Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(150));
            closed |= response.clicked();
        });
    let wide = !is_narrow(context);
    let width = if wide {
        (screen.width() - 32.0).min(460.0)
    } else {
        screen.width()
    };
    // Sit on the bottom edge, using the height measured last frame (an
    // anchored area would get too little room on its first frame).
    let height_id = Id::unique(id).with("height");
    let height: f32 = context
        .data(|data| data.get_temp(height_id))
        .unwrap_or(screen.height() * 0.6);
    let (left, top) = if wide {
        (
            screen.center().x - width / 2.0,
            (screen.center().y - height / 2.0).max(screen.top() + 24.0),
        )
    } else {
        (
            screen.left(),
            (screen.bottom() - height).max(screen.top() + screen.height() * 0.08),
        )
    };
    let shown = egui::Area::new(Id::unique(id))
        .order(Order::Foreground)
        .fixed_pos(pos2(left, top))
        .constrain(false)
        .show(context, |ui| {
            // An area only gets the room between panels; the sheet covers
            // the tab bar too.
            ui.set_max_height(screen.height());
            egui::Frame::new()
                .fill(palette.background)
                .stroke(Stroke::new(1.0_f32, palette.stroke))
                .corner_radius(if wide {
                    CornerRadius::same(14)
                } else {
                    CornerRadius {
                        nw: 18,
                        ne: 18,
                        sw: 0,
                        se: 0,
                    }
                })
                .inner_margin(egui::Margin {
                    left: 16,
                    right: 16,
                    top: 8,
                    bottom: 24,
                })
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    // The grab handle, for a sheet.
                    if !wide {
                        let (handle, _) =
                            ui.allocate_exact_size(vec2(width - 32.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(
                            egui::Rect::from_center_size(handle.center(), vec2(40.0, 5.0)),
                            CornerRadius::same(3),
                            palette.stroke,
                        );
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).heading());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let done = ui.add(
                                egui::Button::new(
                                    RichText::new(tr("Done")).color(palette.on_accent).strong(),
                                )
                                .fill(palette.accent)
                                .min_size(vec2(72.0, TOUCH)),
                            );
                            closed |= done.clicked();
                        });
                    });
                    ui.add_space(6.0);
                    let scroll = egui::ScrollArea::vertical()
                        .max_height(screen.height() * 0.8)
                        .show(ui, contents);
                    // How much taller the sheet wants to be than shown.
                    let hidden = scroll.content_size.y - scroll.inner_rect.height();
                    (scroll.inner, hidden.max(0.0))
                })
                .inner
        });
    let (inner, hidden) = shown.inner;
    let measured = (shown.response.rect.height() + hidden).min(screen.height() * 0.92);
    if (measured - height).abs() > 0.5 {
        context.data_mut(|data| data.insert_temp(height_id, measured));
        context.request_repaint();
    }
    Sheet { closed, inner }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_on_its_side_is_still_a_phone() {
        let size = |width: f32, height: f32| vec2(width, height);
        // Phones, upright and on their side.
        assert!(is_narrow_size(size(390.0, 844.0)));
        assert!(is_narrow_size(size(844.0, 390.0)));
        assert!(is_landscape_size(size(844.0, 390.0)));
        assert!(!is_landscape_size(size(390.0, 844.0)));
        assert!(
            is_narrow_size(size(932.0, 430.0)),
            "a large phone on its side"
        );
        // Tablets and computers, however they are held.
        assert!(!is_narrow_size(size(1024.0, 768.0)));
        assert!(!is_narrow_size(size(768.0, 1024.0)));
        assert!(!is_narrow_size(size(1280.0, 720.0)));
        assert!(!is_narrow_size(size(1440.0, 900.0)));
    }
}
