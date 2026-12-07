//! Холст программы: композиция, рамки источников и оверлей записи.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind};

use crate::app::RecorderApp;
use crate::model::{CanvasRect, SourceKind};
use crate::ui::{format_duration, theme, TEXT_WEAK};

pub fn panel(app: &mut RecorderApp, ui: &mut egui::Ui) {
    let size = egui::vec2(
        ui.available_width().max(240.0),
        (ui.available_height() - 76.0).max(160.0),
    );
    let (response, painter) = ui.allocate_painter(size, Sense::click());
    let outer = response.rect;
    painter.rect_filled(outer, CornerRadius::same(8), theme::BG_PANEL);

    let scene = app.cfg.active_scene().cloned();
    let scene_name = scene
        .as_ref()
        .map(|scene| scene.name.clone())
        .unwrap_or_else(|| "нет сцены".to_string());
    let (canvas_w, canvas_h) = (app.cfg.settings.canvas_w, app.cfg.settings.canvas_h);

    let header = Rect::from_min_max(outer.min, egui::pos2(outer.max.x, outer.min.y + 26.0));
    painter.text(
        header.min + egui::vec2(12.0, 7.0),
        Align2::LEFT_TOP,
        format!("ПРОГРАММА · {scene_name}"),
        FontId::proportional(12.0),
        theme::TEXT,
    );
    let source_note = app
        .preview
        .as_ref()
        .map(|preview| format!(" · превью: {}", preview.source_name))
        .unwrap_or_default();
    painter.text(
        header.right_top() + egui::vec2(-12.0, 7.0),
        Align2::RIGHT_TOP,
        format!(
            "{}×{} · {} fps · {}{}",
            canvas_w,
            canvas_h,
            app.cfg.settings.fps,
            app.cfg.settings.encoder.label(),
            source_note
        ),
        FontId::proportional(11.0),
        TEXT_WEAK,
    );

    let area = Rect::from_min_max(
        egui::pos2(outer.min.x + 12.0, header.max.y + 4.0),
        egui::pos2(outer.max.x - 12.0, outer.max.y - 12.0),
    );
    if area.width() < 8.0 || area.height() < 8.0 {
        return;
    }
    let aspect = canvas_w.max(1) as f32 / canvas_h.max(1) as f32;
    let inner = fit(area, aspect);
    painter.rect_filled(inner, CornerRadius::same(4), Color32::BLACK);

    let preview_source = app.preview.as_ref().map(|preview| preview.source_id);
    let preview_texture = app.preview_texture.clone();

    if let Some(scene) = &scene {
        for source in scene.sources.iter().rev() {
            if !source.visible {
                continue;
            }
            let rect = map_rect(inner, source.canvas, canvas_w, canvas_h);
            if !rect.intersects(inner) {
                continue;
            }

            let texture = match source.kind {
                SourceKind::Image => app.image_texture(ui.ctx(), &source.target),
                _ if preview_source == Some(source.id) => preview_texture.clone(),
                _ => None,
            };

            match texture {
                Some(texture) => {
                    painter.image(
                        texture.id(),
                        rect,
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                None => {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(3),
                        Color32::from_rgba_unmultiplied(20, 22, 27, 150),
                    );
                    if rect.width() > 90.0 && rect.height() > 34.0 {
                        let label = match source.kind {
                            SourceKind::Image => "картинка",
                            SourceKind::Browser => "браузер",
                            SourceKind::Window => "окно",
                            SourceKind::Display => "экран",
                        };
                        painter.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            format!("{}\n{label}", source.name),
                            FontId::proportional(11.0),
                            TEXT_WEAK,
                        );
                    }
                }
            }

            let selected = app.selected_source == Some(source.id);
            let stroke = if selected {
                Stroke::new(1.6, theme::ACCENT)
            } else {
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42))
            };
            painter.rect_stroke(rect, CornerRadius::same(3), stroke, StrokeKind::Inside);
            if rect.width() > 80.0 && rect.height() > 26.0 {
                painter.text(
                    rect.left_top() + egui::vec2(6.0, 4.0),
                    Align2::LEFT_TOP,
                    &source.name,
                    FontId::proportional(10.0),
                    if selected { theme::ACCENT } else { TEXT_WEAK },
                );
            }
        }
    }

    if let Some(session) = &app.session {
        let live = session.kind.is_live();
        let color = if live { theme::LIVE } else { theme::DANGER };
        painter.rect_stroke(
            outer,
            CornerRadius::same(8),
            Stroke::new(2.0, color),
            StrokeKind::Inside,
        );

        let badge = format!(
            "{}  {}",
            if live { "LIVE" } else { "REC" },
            format_duration(session.elapsed())
        );
        let badge_rect = Rect::from_min_size(
            inner.left_top() + egui::vec2(10.0, 10.0),
            egui::vec2(150.0, 26.0),
        );
        painter.rect_filled(
            badge_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(0, 0, 0, 175),
        );
        painter.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            &badge,
            FontId::monospace(13.0),
            color,
        );

        let stats = format!(
            "{} · {} · дроп {}",
            session.stats.fps_text(),
            session.stats.bitrate_text(),
            session.stats.dropped
        );
        let timer_rect = Rect::from_min_size(
            inner.left_bottom() + egui::vec2(10.0, -58.0),
            egui::vec2(250.0, 48.0),
        );
        painter.rect_filled(
            timer_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(0, 0, 0, 185),
        );
        painter.text(
            timer_rect.min + egui::vec2(10.0, 6.0),
            Align2::LEFT_TOP,
            format_duration(session.elapsed()),
            FontId::monospace(21.0),
            color,
        );
        painter.text(
            timer_rect.min + egui::vec2(10.0, 31.0),
            Align2::LEFT_TOP,
            stats,
            FontId::proportional(10.0),
            TEXT_WEAK,
        );
    } else if app.ffmpeg.is_none() {
        painter.text(
            inner.center(),
            Align2::CENTER_CENTER,
            "ffmpeg не найден — запись недоступна",
            FontId::proportional(13.0),
            theme::DANGER,
        );
    }

    if response.clicked() {
        if let Some(position) = response.interact_pointer_pos() {
            if inner.contains(position) && inner.width() > 0.0 && inner.height() > 0.0 {
                let cx =
                    ((position.x - inner.min.x) / inner.width() * canvas_w.max(1) as f32) as i32;
                let cy =
                    ((position.y - inner.min.y) / inner.height() * canvas_h.max(1) as f32) as i32;
                if let Some(scene) = app.cfg.active_scene() {
                    let hit = scene
                        .sources
                        .iter()
                        .find(|source| {
                            source.visible
                                && cx >= source.canvas.x
                                && cy >= source.canvas.y
                                && cx <= source.canvas.x + source.canvas.w as i32
                                && cy <= source.canvas.y + source.canvas.h as i32
                        })
                        .map(|source| source.id);
                    if let Some(id) = hit {
                        app.selected_source = Some(id);
                    }
                }
            }
        }
    }
}

fn fit(area: Rect, aspect: f32) -> Rect {
    let mut width = area.width().max(1.0);
    let mut height = width / aspect;
    if height > area.height() {
        height = area.height().max(1.0);
        width = height * aspect;
    }
    Rect::from_center_size(area.center(), egui::vec2(width, height))
}

fn map_rect(inner: Rect, rect: CanvasRect, canvas_w: u32, canvas_h: u32) -> Rect {
    let sx = inner.width() / canvas_w.max(1) as f32;
    let sy = inner.height() / canvas_h.max(1) as f32;
    Rect::from_min_size(
        inner.min + egui::vec2(rect.x as f32 * sx, rect.y as f32 * sy),
        egui::vec2(rect.w.max(1) as f32 * sx, rect.h.max(1) as f32 * sy),
    )
}
