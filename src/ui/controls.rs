//! Кнопки запуска записи, стрима и комбинированного режима.

use eframe::egui::{self, RichText};

use crate::app::{RecorderApp, RunMode};
use crate::media::SessionKind;
use crate::ui::{theme, TEXT_WEAK};

pub fn bar(app: &mut RecorderApp, ui: &mut egui::Ui) {
    let kind = app.session.as_ref().map(|session| session.kind);
    let busy = kind.is_some();
    let ready = app.probe.is_some();

    ui.horizontal(|ui| {
        let record = ui
            .add_enabled_ui(!busy || kind == Some(SessionKind::Recording), |ui| {
                theme::button(
                    ui,
                    if kind == Some(SessionKind::Recording) {
                        "Остановить запись"
                    } else {
                        "Записать"
                    },
                    theme::DANGER,
                )
            })
            .inner;
        if record.clicked() {
            if kind == Some(SessionKind::Recording) {
                app.stop();
            } else if ready {
                app.start(RunMode::Record);
            } else {
                app.toast(crate::app::FFMPEG_HINT, true);
            }
        }

        let stream = ui
            .add_enabled_ui(!busy || kind == Some(SessionKind::Streaming), |ui| {
                theme::button(
                    ui,
                    if kind == Some(SessionKind::Streaming) {
                        "Остановить стрим"
                    } else {
                        "Стрим"
                    },
                    theme::LIVE,
                )
            })
            .inner;
        if stream.clicked() {
            if kind == Some(SessionKind::Streaming) {
                app.stop();
            } else if ready {
                app.start(RunMode::Stream);
            } else {
                app.toast(crate::app::FFMPEG_HINT, true);
            }
        }

        let both = ui
            .add_enabled_ui(!busy || kind == Some(SessionKind::Both), |ui| {
                theme::button(
                    ui,
                    if kind == Some(SessionKind::Both) {
                        "Остановить всё"
                    } else {
                        "Запись + стрим"
                    },
                    theme::ACCENT,
                )
            })
            .inner;
        if both.clicked() {
            if kind == Some(SessionKind::Both) {
                app.stop();
            } else if ready {
                app.start(RunMode::Both);
            } else {
                app.toast(crate::app::FFMPEG_HINT, true);
            }
        }

        if busy && ui.button("Стоп").clicked() {
            app.stop();
        }

        ui.separator();
        if ui.button("Папка записей").clicked() {
            app.open_output_dir();
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let key_state = if app.cfg.settings.stream.key.trim().is_empty() {
                "ключ не задан".to_string()
            } else {
                format!("ключ {}", app.cfg.settings.stream.masked_key())
            };
            if ui
                .label(RichText::new(key_state).small().color(TEXT_WEAK))
                .clicked()
            {
                app.toast("Ключ стрима задаётся справа в блоке «Вещание».", false);
            }
        });
    });

    if !ready {
        ui.add_space(4.0);
        ui.label(
            RichText::new(if app.ffmpeg.is_some() {
                "Проверяю ffmpeg и аппаратные кодировщики…"
            } else if app.probe_error.is_some() {
                "ffmpeg не найден — запись и стрим недоступны."
            } else {
                "Ищу ffmpeg…"
            })
            .small()
            .color(theme::DANGER),
        );
    }
}
