//! Подтверждения, журнал, «О программе» и всплывающие сообщения.

use eframe::egui::{self, Align2, RichText};

use crate::app::{Confirm, RecorderApp, APP_NAME, APP_VERSION};
use crate::ui::{theme, TEXT_WEAK};

pub fn windows(app: &mut RecorderApp, ctx: &egui::Context) {
    confirm_window(app, ctx);
    log_window(app, ctx);
    about_window(app, ctx);
    toast(app, ctx);
}

fn confirm_window(app: &mut RecorderApp, ctx: &egui::Context) {
    let Some(confirm) = app.confirm else {
        return;
    };
    let text = match confirm {
        Confirm::Scene(id) => app
            .cfg
            .scenes
            .iter()
            .find(|scene| scene.id == id)
            .map(|scene| format!("Удалить сцену «{}» и все её источники?", scene.name))
            .unwrap_or_else(|| "Удалить сцену?".to_string()),
        Confirm::Source(id) => app
            .cfg
            .active_scene()
            .and_then(|scene| scene.sources.iter().find(|source| source.id == id))
            .map(|source| format!("Удалить источник «{}»?", source.name))
            .unwrap_or_else(|| "Удалить источник?".to_string()),
    };

    let mut open = true;
    let mut accepted = false;
    let mut cancelled = false;
    egui::Window::new("Подтверждение")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(text);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Удалить").clicked() {
                    accepted = true;
                }
                if ui.button("Отмена").clicked() {
                    cancelled = true;
                }
            });
        });

    if accepted {
        match confirm {
            Confirm::Scene(id) => app.remove_scene(id),
            Confirm::Source(id) => app.remove_source(id),
        }
        app.confirm = None;
    } else if cancelled || !open {
        app.confirm = None;
    }
}

fn log_window(app: &mut RecorderApp, ctx: &egui::Context) {
    if !app.show_log {
        return;
    }
    let mut open = app.show_log;
    egui::Window::new("Журнал ffmpeg")
        .open(&mut open)
        .default_size([820.0, 480.0])
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Скопировать").clicked() {
                    let mut text = app.log.iter().cloned().collect::<Vec<_>>().join("\n");
                    if let Some(session) = &app.session {
                        text.push_str("\n--- ffmpeg ---\n");
                        text.push_str(&session.last_log(80));
                    }
                    ui.ctx().copy_text(text);
                }
                if ui.button("Очистить").clicked() {
                    app.log.clear();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::weak(ui, format!("строк: {}", app.log.len()));
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("log_scroll")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &app.log {
                        ui.label(RichText::new(line).monospace().size(11.0).color(
                            if line.contains("Внимание") || line.contains("ошибка") {
                                theme::WARN
                            } else {
                                TEXT_WEAK
                            },
                        ));
                    }
                    if let Some(session) = &app.session {
                        ui.add_space(8.0);
                        ui.separator();
                        for line in session.log.iter().rev().take(40).rev() {
                            ui.label(RichText::new(line).monospace().size(11.0).color(TEXT_WEAK));
                        }
                    }
                });
        });
    app.show_log = open;
}

fn about_window(app: &mut RecorderApp, ctx: &egui::Context) {
    if !app.show_about {
        return;
    }
    let mut open = app.show_about;
    let mut close_window = false;
    egui::Window::new("О программе")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.heading(format!("{APP_NAME} {APP_VERSION}"));
            theme::weak(ui, "Лёгкий рекордер и RTMP-стример: Rust + egui + ffmpeg.");
            ui.add_space(8.0);
            ui.label("Запись игр и рабочего стола, сцены, браузер, картинки, звук и стрим по ключу.");
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Файлы сохраняются в папку «Видео»: zrecorder_1.mp4, zrecorder_2.mp4 и так далее.",
                )
                .small()
                .color(TEXT_WEAK),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Для минимальной нагрузки: источник «Захват экрана» (DXGI) + аппаратный \
                     кодировщик + 720p30. Превью на время записи отключается автоматически.",
                )
                .small()
                .color(TEXT_WEAK),
            );
            ui.add_space(10.0);
            if ui.button("Закрыть").clicked() {
                close_window = true;
            }
        });
    app.show_about = open && !close_window;
}

fn toast(app: &RecorderApp, ctx: &egui::Context) {
    let Some(toast) = &app.toast else {
        return;
    };
    let color = if toast.error {
        theme::DANGER
    } else {
        theme::LIVE
    };
    egui::Area::new(egui::Id::new("toast"))
        .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -54.0))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme::BG_PANEL)
                .stroke(egui::Stroke::new(1.0, color))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_max_width(620.0);
                    ui.label(RichText::new(&toast.text).color(theme::TEXT));
                });
        });
}
