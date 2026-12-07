//! Источники сцены и их свойства.

use eframe::egui::{self, RichText};

use crate::app::{Confirm, RecorderApp};
use crate::model::{CanvasRect, Fit, Id, Source, SourceKind};
use crate::ui::{theme, TEXT_WEAK};

pub fn panel(app: &mut RecorderApp, ui: &mut egui::Ui) {
    theme::section(ui, "ИСТОЧНИКИ");

    ui.horizontal(|ui| {
        ui.menu_button("+ Источник", |ui| {
            for kind in SourceKind::ALL {
                if ui.button(kind.label()).on_hover_text(kind.hint()).clicked() {
                    app.add_source(kind);
                    ui.close();
                }
            }
        });
        if ui.button("Удалить").clicked() {
            if let Some(id) = app.selected_source {
                app.confirm = Some(Confirm::Source(id));
            }
        }
        if ui.button("Выше").clicked() {
            if let Some(id) = app.selected_source {
                app.move_source(id, -1);
            }
        }
        if ui.button("Ниже").clicked() {
            if let Some(id) = app.selected_source {
                app.move_source(id, 1);
            }
        }
    });

    ui.add_space(4.0);
    let sources: Vec<(Id, String, bool, SourceKind)> = app
        .cfg
        .active_scene()
        .map(|scene| {
            scene
                .sources
                .iter()
                .map(|source| (source.id, source.name.clone(), source.visible, source.kind))
                .collect()
        })
        .unwrap_or_default();

    if sources.is_empty() {
        theme::weak(
            ui,
            "Источников нет. Добавьте «Захват экрана» для рабочего стола или «Игра / окно».",
        );
    }

    for (id, name, visible, kind) in sources {
        ui.horizontal(|ui| {
            let mut is_visible = visible;
            if ui.checkbox(&mut is_visible, "").changed() {
                app.set_source_visible(id, is_visible);
            }
            let selected = app.selected_source == Some(id);
            if ui.selectable_label(selected, &name).clicked() {
                app.selected_source = Some(id);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::tag(ui, kind.short(), theme::ACCENT);
            });
        });
    }
    theme::weak(ui, "Первый источник в списке — верхний слой.");

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);

    let Some(id) = app.selected_source else {
        return;
    };
    let Some(mut draft) = app
        .cfg
        .active_scene()
        .and_then(|scene| scene.sources.iter().find(|source| source.id == id))
        .cloned()
    else {
        return;
    };

    properties(app, ui, &mut draft, id);
}

fn properties(app: &mut RecorderApp, ui: &mut egui::Ui, draft: &mut Source, id: Id) {
    let mut changed = false;
    let (canvas_w, canvas_h) = (app.cfg.settings.canvas_w, app.cfg.settings.canvas_h);

    theme::section(ui, "СВОЙСТВА ИСТОЧНИКА");
    ui.horizontal(|ui| {
        ui.label(RichText::new("Название").small().color(TEXT_WEAK));
        let mut name = draft.name.clone();
        if ui
            .add_sized(
                [ui.available_width().max(80.0), 22.0],
                egui::TextEdit::singleline(&mut name),
            )
            .changed()
        {
            draft.name = name;
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        theme::tag(ui, draft.kind.short(), theme::ACCENT);
        theme::weak(ui, draft.kind.label());
    });
    ui.add_space(4.0);

    match draft.kind {
        SourceKind::Display => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Монитор").small().color(TEXT_WEAK));
                let mut monitor: u32 = draft.target.trim().parse().unwrap_or(0);
                egui::ComboBox::from_id_salt("source_monitor")
                    .width(150.0)
                    .selected_text(format!("Монитор {monitor}"))
                    .show_ui(ui, |ui| {
                        for index in 0..4u32 {
                            ui.selectable_value(&mut monitor, index, format!("Монитор {index}"));
                        }
                    });
                let as_text = monitor.to_string();
                if as_text != draft.target {
                    draft.target = as_text;
                    changed = true;
                }
            });
            theme::weak(
                ui,
                "DXGI снимает кадры с GPU. Такой источник почти не нагружает процессор.",
            );
        }
        SourceKind::Window => {
            ui.label(RichText::new("Заголовок окна").small().color(TEXT_WEAK));
            let mut target = draft.target.clone();
            if ui.text_edit_singleline(&mut target).changed() {
                draft.target = target;
                changed = true;
            }
            ui.horizontal(|ui| {
                if ui.button("Обновить список").clicked() {
                    app.refresh_windows();
                }
                if ui.button("CS 1.6").clicked() {
                    draft.target = "Counter-Strike".to_string();
                    changed = true;
                    app.toast(
                        "Для CS 1.6 включите оконный режим (Windowed) — так захват стабильнее.",
                        false,
                    );
                }
            });
            let windows = app.windows.clone();
            egui::ComboBox::from_id_salt("window_pick")
                .width(ui.available_width())
                .selected_text(if draft.target.is_empty() {
                    "выбрать окно…".to_string()
                } else {
                    draft.target.clone()
                })
                .show_ui(ui, |ui| {
                    for title in windows {
                        if ui.selectable_label(draft.target == title, &title).clicked() {
                            draft.target = title.clone();
                            changed = true;
                        }
                    }
                });
            theme::weak(
                ui,
                "Окно должно быть видимым и не свёрнутым. Полноэкранный DirectDraw может \
                 давать чёрный кадр — используйте оконный режим.",
            );
        }
        SourceKind::Browser => {
            ui.label(RichText::new("Адрес страницы").small().color(TEXT_WEAK));
            let mut target = draft.target.clone();
            if ui.text_edit_singleline(&mut target).changed() {
                draft.target = target;
                changed = true;
            }
            ui.horizontal(|ui| {
                if ui.button("Открыть в браузере").clicked() {
                    app.open_browser_for(draft);
                }
                theme::weak(ui, "окно поставьте в область ниже");
            });
            theme::weak(
                ui,
                "Снимается область рабочего стола. Держите окно браузера на этом месте и \
                 не перекрывайте другими окнами.",
            );
        }
        SourceKind::Image => {
            ui.label(RichText::new("Файл PNG/JPG").small().color(TEXT_WEAK));
            ui.horizontal(|ui| {
                let mut target = draft.target.clone();
                if ui.text_edit_singleline(&mut target).changed() {
                    draft.target = target;
                    changed = true;
                }
                if ui.button("Файл…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Изображения", &["png", "jpg", "jpeg", "webp"])
                        .pick_file()
                    {
                        draft.target = path.to_string_lossy().to_string();
                        changed = true;
                    }
                }
            });
        }
    }

    ui.add_space(6.0);
    theme::section(ui, "ПОЛОЖЕНИЕ НА ХОЛСТЕ");
    ui.horizontal(|ui| {
        changed |= drag_i(ui, "X", &mut draft.canvas.x, -4000..=4000);
        changed |= drag_i(ui, "Y", &mut draft.canvas.y, -4000..=4000);
    });
    ui.horizontal(|ui| {
        changed |= drag_u(ui, "Ш", &mut draft.canvas.w, 16..=8192);
        changed |= drag_u(ui, "В", &mut draft.canvas.h, 16..=8192);
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Масштаб").small().color(TEXT_WEAK));
        let mut fit = draft.fit;
        egui::ComboBox::from_id_salt("source_fit")
            .width(120.0)
            .selected_text(fit.label())
            .show_ui(ui, |ui| {
                for value in Fit::ALL {
                    ui.selectable_value(&mut fit, value, value.label());
                }
            });
        if fit != draft.fit {
            draft.fit = fit;
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        if ui.button("На весь холст").clicked() {
            draft.canvas = CanvasRect::full(canvas_w, canvas_h);
            changed = true;
        }
        if ui.button("По центру").clicked() {
            draft.canvas.x = ((canvas_w.saturating_sub(draft.canvas.w)) / 2) as i32;
            draft.canvas.y = ((canvas_h.saturating_sub(draft.canvas.h)) / 2) as i32;
            changed = true;
        }
    });

    if draft.kind == SourceKind::Browser {
        ui.add_space(6.0);
        theme::section(ui, "ОБЛАСТЬ ЭКРАНА");
        ui.horizontal(|ui| {
            changed |= drag_i(ui, "X", &mut draft.screen.x, -4000..=4000);
            changed |= drag_i(ui, "Y", &mut draft.screen.y, -4000..=4000);
        });
        ui.horizontal(|ui| {
            changed |= drag_u(ui, "Ш", &mut draft.screen.w, 64..=3840);
            changed |= drag_u(ui, "В", &mut draft.screen.h, 64..=2160);
        });
        theme::weak(
            ui,
            "Куда поставить окно браузера. Ширина и высота должны быть чётными.",
        );
    }

    let mut visible = draft.visible;
    if ui.checkbox(&mut visible, "Источник видим").changed() {
        draft.visible = visible;
        changed = true;
    }

    if changed {
        app.apply_source(id, draft.clone());
    }
}

fn drag_i(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut i32,
    range: std::ops::RangeInclusive<i32>,
) -> bool {
    ui.label(RichText::new(label).small().color(TEXT_WEAK));
    ui.add(
        egui::DragValue::new(value)
            .range(range)
            .speed(1.0)
            .max_decimals(0),
    )
    .changed()
}

fn drag_u(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
) -> bool {
    ui.label(RichText::new(label).small().color(TEXT_WEAK));
    ui.add(
        egui::DragValue::new(value)
            .range(range)
            .speed(1.0)
            .max_decimals(0),
    )
    .changed()
}
