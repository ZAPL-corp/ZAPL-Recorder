//! Общие панели интерфейса.

pub mod controls;
pub mod dialogs;
pub mod preview;
pub mod scenes;
pub mod sidebar;
pub mod sources;
pub mod theme;

use std::time::Duration;

use eframe::egui::{self, RichText};

use crate::app::{Confirm, RecorderApp};
use crate::model::SourceKind;
use crate::sys;
use crate::ui::theme::TEXT_WEAK;

pub fn format_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn top_bar(app: &mut RecorderApp, ui: &mut egui::Ui) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("Файл", |ui| {
            if ui.button("Открыть папку записей").clicked() {
                app.open_output_dir();
                ui.close();
            }
            if ui.button("Сохранить настройки").clicked() {
                app.save_now(true);
                ui.close();
            }
            if ui.button("Проверить ffmpeg").clicked() {
                app.refresh_ffmpeg();
                ui.close();
            }
            ui.separator();
            if ui.button("Выход").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });

        ui.menu_button("Сцены", |ui| {
            if ui.button("Добавить сцену").clicked() {
                app.add_scene();
                ui.close();
            }
            if ui.button("Дублировать текущую").clicked() {
                app.duplicate_scene();
                ui.close();
            }
            if ui.button("Удалить текущую").clicked() {
                app.confirm = Some(Confirm::Scene(app.cfg.active_scene));
                ui.close();
            }
        });

        ui.menu_button("Источники", |ui| {
            for kind in SourceKind::ALL {
                if ui.button(kind.label()).on_hover_text(kind.hint()).clicked() {
                    app.add_source(kind);
                    ui.close();
                }
            }
        });

        ui.menu_button("Инструменты", |ui| {
            if ui.button("Обновить список окон").clicked() {
                app.refresh_windows();
                ui.close();
            }
            if ui.button("Журнал ffmpeg").clicked() {
                app.show_log = true;
                ui.close();
            }
        });

        ui.menu_button("Справка", |ui| {
            if ui.button("О программе").clicked() {
                app.show_about = true;
                ui.close();
            }
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (text, color) = if let Some(probe) = &app.probe {
                (format!("ffmpeg · {}", probe.summary()), theme::LIVE)
            } else if let Some(error) = &app.probe_error {
                let short: String = error.chars().take(48).collect();
                (format!("ffmpeg: {short}"), theme::DANGER)
            } else {
                ("Проверяю ffmpeg…".to_string(), theme::WARN)
            };
            if ui
                .label(RichText::new(text).small().color(color))
                .on_hover_text("Нажмите, чтобы проверить ffmpeg ещё раз")
                .clicked()
            {
                app.refresh_ffmpeg();
            }
        });
    });
}

pub fn toolbar(app: &mut RecorderApp, ui: &mut egui::Ui) {
    let settings = &app.cfg.settings;
    let summary = format!(
        "{}×{} · {} fps · {} кбит/с · {}",
        settings.canvas_w,
        settings.canvas_h,
        settings.fps,
        settings.bitrate_kbps,
        settings.encoder.label()
    );

    ui.horizontal(|ui| {
        ui.label(RichText::new("Пресет").small().color(TEXT_WEAK));
        if ui
            .button("540p30")
            .on_hover_text("Для слабого ПК: заметно меньше нагрузка")
            .clicked()
        {
            app.cfg.settings.bitrate_kbps = 2500;
            app.cfg.settings.fps = 30;
            app.apply_resolution(960, 540);
        }
        if ui.button("720p30").clicked() {
            app.cfg.settings.canvas_w = 1280;
            app.cfg.settings.canvas_h = 720;
            app.cfg.settings.fps = 30;
            app.cfg.settings.bitrate_kbps = 4500;
            app.apply_resolution(1280, 720);
        }
        if ui.button("1080p30").clicked() {
            app.cfg.settings.canvas_w = 1920;
            app.cfg.settings.canvas_h = 1080;
            app.cfg.settings.fps = 30;
            app.cfg.settings.bitrate_kbps = 8000;
            app.apply_resolution(1920, 1080);
        }
        let (screen_w, screen_h) = sys::screen_size();
        if ui.button("Как экран").clicked() {
            app.cfg.settings.fps = 30;
            app.cfg.settings.bitrate_kbps = (screen_w * screen_h / 230).max(2500);
            app.apply_resolution(crate::model::even(screen_w), crate::model::even(screen_h));
        }
        ui.separator();
        ui.label(RichText::new(summary).small().color(TEXT_WEAK));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Проверить ffmpeg").clicked() {
                app.refresh_ffmpeg();
            }
            let mut preview = app.cfg.settings.preview_enabled;
            if ui.checkbox(&mut preview, "Превью 1 fps").changed() {
                app.cfg.settings.preview_enabled = preview;
                if preview {
                    app.request_preview_restart(200);
                } else {
                    app.stop_preview();
                }
                app.mark_dirty(false);
            }
        });
    });
}

pub fn status_bar(app: &mut RecorderApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (tag, tag_color, timer, subtitle) = if let Some(session) = &app.session {
            let live = session.kind.is_live();
            let tag = if live { "LIVE" } else { "REC" };
            let color = if live { theme::LIVE } else { theme::DANGER };
            let session_stats = format!(
                "{} · {} · дроп {}",
                session.stats.fps_text(),
                session.stats.bitrate_text(),
                session.stats.dropped
            );
            (
                tag,
                color,
                format_duration(session.elapsed()),
                format!("{} · {}", session.kind.label(), session_stats),
            )
        } else {
            (
                "IDLE",
                theme::TEXT_WEAK,
                "00:00".to_string(),
                if app.cfg.settings.preview_enabled {
                    "Готов · превью включено".to_string()
                } else {
                    "Готов к записи".to_string()
                },
            )
        };

        theme::inset().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tag).size(10.0).strong().color(tag_color));
                ui.label(RichText::new(timer).monospace().size(21.0).strong().color(
                    if app.session.is_some() {
                        tag_color
                    } else {
                        theme::TEXT
                    },
                ));
            });
        });
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.add_space(1.0);
            ui.label(RichText::new(subtitle).small().color(TEXT_WEAK));
            let output = if let Some(session) = &app.session {
                session
                    .output
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| "RTMP".to_string())
            } else {
                app.cfg.settings.output_dir.clone()
            };
            let short: String = output
                .chars()
                .rev()
                .take(64)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            ui.label(RichText::new(short).size(10.0).color(theme::TEXT_WEAK));
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let load = app.cpu.load();
            let color = if load <= 15 {
                theme::LIVE
            } else if load <= 40 {
                theme::WARN
            } else {
                theme::DANGER
            };
            ui.label(
                RichText::new(format!("CPU {load}%"))
                    .monospace()
                    .size(14.0)
                    .strong()
                    .color(color),
            )
            .on_hover_text("Общая загрузка процессора, обновляется раз в секунду");
            ui.separator();
            if ui.button("Папка").clicked() {
                app.open_output_dir();
            }
            if ui.button("Журнал").clicked() {
                app.show_log = true;
            }
            if ui.button("Стоп").clicked() {
                app.stop();
            }
        });
    });
}
