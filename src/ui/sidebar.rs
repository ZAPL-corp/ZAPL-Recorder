//! Правая панель: стрим, звук, качество и папка записей.

use eframe::egui::{self, RichText};

use crate::app::RecorderApp;
use crate::media::ffmpeg::Probe;
use crate::model::{even, Container, EncoderChoice, Platform, SourceKind};
use crate::ui::{theme, TEXT_WEAK};

pub fn panel(app: &mut RecorderApp, ui: &mut egui::Ui) {
    let mut changed = false;
    let mut refresh_ffmpeg = false;

    theme::section(ui, "ВЕЩАНИЕ");
    theme::card().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Площадка").small().color(TEXT_WEAK));
            let mut platform = app.cfg.settings.stream.platform;
            egui::ComboBox::from_id_salt("platform")
                .width(150.0)
                .selected_text(platform.label())
                .show_ui(ui, |ui| {
                    for value in Platform::ALL {
                        ui.selectable_value(&mut platform, value, value.label());
                    }
                });
            if platform != app.cfg.settings.stream.platform {
                app.cfg.settings.stream.platform = platform;
                if platform != Platform::Custom {
                    app.cfg.settings.stream.url = platform.default_url().to_string();
                }
                changed = true;
            }
        });

        ui.label(RichText::new("RTMP-сервер").small().color(TEXT_WEAK));
        if ui
            .add(
                egui::TextEdit::singleline(&mut app.cfg.settings.stream.url)
                    .hint_text("rtmp://live.twitch.tv/app"),
            )
            .changed()
        {
            changed = true;
        }

        ui.label(RichText::new("Ключ стрима").small().color(TEXT_WEAK));
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut app.cfg.settings.stream.key)
                .password(!app.show_key)
                .hint_text("live_…");
            if ui.add(edit).changed() {
                changed = true;
            }
            if ui
                .button(if app.show_key {
                    "Скрыть"
                } else {
                    "Показать"
                })
                .clicked()
            {
                app.show_key = !app.show_key;
            }
        });
        theme::weak(
            ui,
            format!("Ключ: {}", app.cfg.settings.stream.masked_key()),
        );
        theme::weak(
            ui,
            "Стрим кодируется тем же аппаратным кодировщиком, что и запись.",
        );
    });

    ui.add_space(8.0);
    theme::section(ui, "ЗВУК");
    theme::card().show(ui, |ui| {
        let devices = app.audio_devices().to_vec();
        let auto_device = app
            .probe
            .as_ref()
            .and_then(|probe| probe.system_device.clone());

        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut app.cfg.settings.audio.system_enabled, "Системный звук")
                .changed()
            {
                changed = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = if let Some(device) = &auto_device {
                    Probe::audio_label(device)
                } else {
                    "Stereo Mix не найден".to_string()
                };
                let short: String = name.chars().take(34).collect();
                ui.label(
                    RichText::new(short)
                        .size(10.0)
                        .color(if auto_device.is_some() {
                            theme::LIVE
                        } else {
                            theme::WARN
                        }),
                );
            });
        });

        let selected_text = if app.cfg.settings.audio.system_device.is_empty() {
            auto_device
                .clone()
                .map(|device| format!("Авто · {}", Probe::audio_label(&device)))
                .unwrap_or_else(|| "Авто (не найден)".to_string())
        } else {
            Probe::audio_label(&app.cfg.settings.audio.system_device)
        };
        egui::ComboBox::from_id_salt("system_device")
            .width(ui.available_width())
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(
                        app.cfg.settings.audio.system_device.is_empty(),
                        "Авто (Стерео микшер)",
                    )
                    .clicked()
                {
                    app.cfg.settings.audio.system_device.clear();
                    changed = true;
                }
                for device in &devices {
                    let label = Probe::audio_label(device);
                    if ui
                        .selectable_label(app.cfg.settings.audio.system_device == *device, label)
                        .clicked()
                    {
                        app.cfg.settings.audio.system_device = device.clone();
                        changed = true;
                    }
                }
            });
        if ui
            .add(
                egui::Slider::new(&mut app.cfg.settings.audio.system_volume, 0.0..=1.5)
                    .text("громкость"),
            )
            .changed()
        {
            changed = true;
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut app.cfg.settings.audio.mic_enabled, "Микрофон")
                .changed()
            {
                changed = true;
            }
        });
        egui::ComboBox::from_id_salt("mic_device")
            .width(ui.available_width())
            .selected_text(if app.cfg.settings.audio.mic_device.is_empty() {
                "Не выбрано".to_string()
            } else {
                Probe::audio_label(&app.cfg.settings.audio.mic_device)
            })
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(app.cfg.settings.audio.mic_device.is_empty(), "Не выбрано")
                    .clicked()
                {
                    app.cfg.settings.audio.mic_device.clear();
                    changed = true;
                }
                for device in &devices {
                    let label = Probe::audio_label(device);
                    if ui
                        .selectable_label(app.cfg.settings.audio.mic_device == *device, label)
                        .clicked()
                    {
                        app.cfg.settings.audio.mic_device = device.clone();
                        changed = true;
                    }
                }
            });
        if ui
            .add(
                egui::Slider::new(&mut app.cfg.settings.audio.mic_volume, 0.0..=1.5)
                    .text("громкость"),
            )
            .changed()
        {
            changed = true;
        }
        if auto_device.is_none() {
            theme::weak(
                ui,
                "Включите «Стерео микшер» в параметрах звука Windows, чтобы писать звук игры.",
            );
        }
    });

    ui.add_space(8.0);
    theme::section(ui, "КАЧЕСТВО");
    theme::card().show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button("540p").clicked() {
                app.cfg.settings.fps = 30;
                app.cfg.settings.bitrate_kbps = 2500;
                app.apply_resolution(960, 540);
            }
            if ui.button("720p").clicked() {
                app.cfg.settings.fps = 30;
                app.cfg.settings.bitrate_kbps = 4500;
                app.apply_resolution(1280, 720);
            }
            if ui.button("1080p").clicked() {
                app.cfg.settings.fps = 30;
                app.cfg.settings.bitrate_kbps = 8000;
                app.apply_resolution(1920, 1080);
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ширина").small().color(TEXT_WEAK));
            let mut width = app.cfg.settings.canvas_w;
            let current_height = app.cfg.settings.canvas_h;
            if ui
                .add(
                    egui::DragValue::new(&mut width)
                        .range(320..=3840)
                        .speed(2.0),
                )
                .changed()
            {
                app.apply_resolution(even(width), current_height);
            }
            ui.label(RichText::new("Высота").small().color(TEXT_WEAK));
            let mut height = app.cfg.settings.canvas_h;
            let current_width = app.cfg.settings.canvas_w;
            if ui
                .add(
                    egui::DragValue::new(&mut height)
                        .range(240..=2160)
                        .speed(2.0),
                )
                .changed()
            {
                app.apply_resolution(current_width, even(height));
            }
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("FPS").small().color(TEXT_WEAK));
            let mut fps = app.cfg.settings.fps;
            egui::ComboBox::from_id_salt("fps")
                .width(72.0)
                .selected_text(fps.to_string())
                .show_ui(ui, |ui| {
                    for value in [15u32, 24, 30, 48, 60] {
                        ui.selectable_value(&mut fps, value, value.to_string());
                    }
                });
            if fps != app.cfg.settings.fps {
                app.cfg.settings.fps = fps;
                changed = true;
            }
            ui.label(RichText::new("Битрейт, кбит/с").small().color(TEXT_WEAK));
            if ui
                .add(
                    egui::DragValue::new(&mut app.cfg.settings.bitrate_kbps)
                        .range(500..=20000)
                        .speed(50.0),
                )
                .changed()
            {
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("Кодировщик").small().color(TEXT_WEAK));
            let mut encoder = app.cfg.settings.encoder;
            egui::ComboBox::from_id_salt("encoder")
                .width(180.0)
                .selected_text(encoder.label())
                .show_ui(ui, |ui| {
                    for value in EncoderChoice::ALL {
                        ui.selectable_value(&mut encoder, value, value.label());
                    }
                });
            if encoder != app.cfg.settings.encoder {
                app.cfg.settings.encoder = encoder;
                changed = true;
            }
        });
        if let Some(probe) = &app.probe {
            if probe.working.is_empty() {
                theme::weak(ui, "Аппаратные кодировщики не найдены — останется x264.");
            } else {
                let names: Vec<&str> = probe.working.iter().map(|choice| choice.label()).collect();
                theme::weak(ui, format!("Доступно: {}", names.join(", ")));
            }
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Контейнер").small().color(TEXT_WEAK));
            let mut container = app.cfg.settings.container;
            egui::ComboBox::from_id_salt("container")
                .width(180.0)
                .selected_text(container.label())
                .show_ui(ui, |ui| {
                    for value in Container::ALL {
                        ui.selectable_value(&mut container, value, value.label());
                    }
                });
            if container != app.cfg.settings.container {
                app.cfg.settings.container = container;
                changed = true;
            }
        });
        ui.checkbox(&mut app.cfg.settings.draw_cursor, "Рисовать курсор мыши");
        theme::weak(
            ui,
            "Замер на этом ноутбуке (A4-9120, AMF): 540p30 — около 13 % CPU, \
             720p30 — около 20 %. Для минимума нагрузки берите 540p30.",
        );
    });

    ui.add_space(8.0);
    theme::section(ui, "ВЫХОД");
    theme::card().show(ui, |ui| {
        ui.label(RichText::new("Папка записей").small().color(TEXT_WEAK));
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut app.cfg.settings.output_dir)
                        .hint_text("C:\\Users\\…\\Videos"),
                )
                .changed()
            {
                changed = true;
            }
            if ui.button("Обзор…").clicked() {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    app.cfg.settings.output_dir = path.to_string_lossy().to_string();
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Открыть папку").clicked() {
                app.open_output_dir();
            }
            theme::weak(ui, "Файлы: zrecorder_1.mp4, zrecorder_2.mp4 …");
        });
    });

    ui.add_space(8.0);
    theme::section(ui, "FFMPEG");
    theme::card().show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut app.cfg.settings.ffmpeg_path)
                        .hint_text("авто: рядом с программой / PATH"),
                )
                .changed()
            {
                changed = true;
            }
            if ui.button("Файл…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("ffmpeg", &["exe"])
                    .pick_file()
                {
                    app.cfg.settings.ffmpeg_path = path.to_string_lossy().to_string();
                    refresh_ffmpeg = true;
                }
            }
        });
        if ui.button("Проверить ffmpeg").clicked() {
            refresh_ffmpeg = true;
        }
        if let Some(probe) = &app.probe {
            theme::weak(
                ui,
                probe
                    .version
                    .clone()
                    .unwrap_or_else(|| "версия неизвестна".to_string()),
            );
        } else if let Some(error) = &app.probe_error {
            theme::weak(ui, error);
        } else {
            theme::weak(ui, "Проверяю кодировщики…");
        }
        theme::weak(
            ui,
            "Для игр и CS 1.6 используйте источник «Игра / окно» и оконный режим игры.",
        );
    });

    if changed {
        app.mark_dirty(false);
    }
    if refresh_ffmpeg {
        app.refresh_ffmpeg();
    }

    if let Some(scene) = app.cfg.active_scene() {
        let display_count = scene
            .sources
            .iter()
            .filter(|source| source.kind == SourceKind::Display)
            .count();
        if display_count > 1 {
            theme::weak(
                ui,
                "Несколько захватов экрана в одной сцене сильно увеличивают нагрузку.",
            );
        }
    }
}
