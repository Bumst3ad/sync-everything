use crate::theme::{self, ACCENT_CS2, ACCENT_ERR, ACCENT_LOL, ACCENT_OK, BORDER, TEXT_MUTED, TEXT_PRIMARY};
use egui::{Color32, RichText, Ui};
use std::path::PathBuf;
use std::time::Duration;
use sync_core::{
    build_sync_plan, AspectMode, MatchMethod, MonitorSpec, Source3DInput, SyncMode, SyncPlan,
};
use sync_platform::backup::restore_backup;
use sync_platform::config_store::{load_settings, profiles_dir, save_settings, AppSettings};
use sync_platform::cs2::{apply_cs2_patch, discover_cs2_configs, preview_cs2_patch};
use sync_platform::lol::{apply_lol_patch, discover_lol_config, preview_lol_patch};
use sync_platform::rawaccel::{
    apply_with_writer, build_or_patch_settings_json, discover_rawaccel, write_profile_file,
};
use sync_platform::watcher::{ProcessWatcher, WatcherConfig};

#[derive(Debug, Clone)]
enum ToastKind {
    Ok,
    Err,
}

pub struct SyncApp {
    settings: AppSettings,
    last_saved_snapshot: String,
    watcher: ProcessWatcher,
    preview_lines: Vec<String>,
    toast: Option<(ToastKind, String)>,
    simulated_proc: String,
    show_breakdown: bool,
    show_lol_tip: bool,
    fine_match_pct: f64,
    match_is_horizontal: bool,
}

impl SyncApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        let mut settings = load_settings();

        if settings.cs2_config_path.is_empty() {
            if let Some(p) = discover_cs2_configs().into_iter().next() {
                settings.cs2_config_path = p.display().to_string();
            }
        }
        if settings.lol_config_path.is_empty() {
            if let Some(p) = discover_lol_config() {
                settings.lol_config_path = p.display().to_string();
            }
        }
        if settings.rawaccel_dir.is_empty() {
            if let Some(ra) = discover_rawaccel() {
                settings.rawaccel_dir = ra.dir.display().to_string();
            }
        }

        let (match_is_horizontal, fine_match_pct) = match settings.match_method {
            MatchMethod::MdvPercent(p) => (false, p),
            MatchMethod::MdhPercent(p) => (true, p),
        };

        let snapshot = serde_json::to_string(&settings).unwrap_or_default();
        Self {
            settings,
            last_saved_snapshot: snapshot,
            watcher: ProcessWatcher::new(),
            preview_lines: Vec::new(),
            toast: None,
            simulated_proc: "explorer.exe".to_string(),
            show_breakdown: false,
            show_lol_tip: true,
            fine_match_pct,
            match_is_horizontal,
        }
    }

    fn current_plan(&self) -> Result<SyncPlan, String> {
        let src = Source3DInput::cs2(
            self.settings.dpi,
            self.settings.cs2_sens,
            self.settings.monitor,
            self.settings.aspect,
        );
        build_sync_plan(src, self.settings.match_method, self.settings.sync_mode)
            .map_err(|e| e.to_string())
    }

    fn persist_if_changed(&mut self) {
        let snap = serde_json::to_string(&self.settings).unwrap_or_default();
        if snap != self.last_saved_snapshot {
            let _ = save_settings(&self.settings);
            self.last_saved_snapshot = snap;
        }
    }

    fn build_preview(&mut self, plan: &SyncPlan) {
        let mut lines = Vec::new();
        if !self.settings.cs2_config_path.is_empty() {
            let p = PathBuf::from(&self.settings.cs2_config_path);
            match preview_cs2_patch(&p, plan.cs2_target_sens) {
                Ok(prev) => lines.push(format!(
                    "CS2: {}  |  {} -> {}",
                    prev.path.display(),
                    prev.old_value.unwrap_or_else(|| "нет".to_string()),
                    prev.new_value
                )),
                Err(e) => lines.push(format!("CS2 ошибка: {e}")),
            }
        } else {
            lines.push("CS2: путь к конфигу не указан (пропустим)".to_string());
        }

        if !self.settings.lol_config_path.is_empty() {
            let p = PathBuf::from(&self.settings.lol_config_path);
            match preview_lol_patch(&p, plan.lol_target_mouse_speed) {
                Ok(prev) => lines.push(format!(
                    "LoL: {}  |  {} -> {}",
                    prev.path.display(),
                    prev.old_value.unwrap_or_else(|| "нет".to_string()),
                    prev.new_value
                )),
                Err(e) => lines.push(format!("LoL ошибка: {e}")),
            }
        } else {
            lines.push("LoL: путь к PersistedSettings.json не указан (пропустим)".to_string());
        }

        if plan.mode != SyncMode::ManualNoRawAccel {
            let ra_dir = self.resolved_rawaccel_dir();
            lines.push(format!(
                "RawAccel: {}  |  Sens multiplier = {:.4}, Y/X ratio = {:.4}",
                ra_dir.join("settings.json").display(),
                plan.rawaccel_lol_mult,
                plan.rawaccel_lol_yx_ratio
            ));
        }

        self.preview_lines = lines;
    }

    fn resolved_rawaccel_dir(&self) -> PathBuf {
        if self.settings.rawaccel_dir.trim().is_empty() {
            profiles_dir()
        } else {
            PathBuf::from(self.settings.rawaccel_dir.trim())
        }
    }

    fn apply_plan(&mut self, plan: &SyncPlan) {
        let mut messages = Vec::new();
        let mut errors = Vec::new();

        if !self.settings.cs2_config_path.trim().is_empty() {
            let p = PathBuf::from(self.settings.cs2_config_path.trim());
            match apply_cs2_patch(&p, plan.cs2_target_sens) {
                Ok(()) => messages.push(format!("CS2 обновлён ({:.4})", plan.cs2_target_sens)),
                Err(e) => errors.push(format!("CS2: {e}")),
            }
        }

        if !self.settings.lol_config_path.trim().is_empty() {
            let p = PathBuf::from(self.settings.lol_config_path.trim());
            match apply_lol_patch(&p, plan.lol_target_mouse_speed) {
                Ok(()) => messages.push(format!(
                    "LoL MouseSpeed = {}",
                    plan.lol_target_mouse_speed
                )),
                Err(e) => errors.push(format!("LoL: {e}")),
            }
        }

        if plan.mode != SyncMode::ManualNoRawAccel {
            let dir = self.resolved_rawaccel_dir();
            let settings_path = dir.join("settings.json");
            let writer_exe = dir.join("writer.exe");
            let existing = std::fs::read_to_string(&settings_path).ok();

            match plan.mode {
                SyncMode::GlobalRawAccel => {
                    match build_or_patch_settings_json(
                        existing.as_deref(),
                        plan.rawaccel_lol_mult,
                        plan.rawaccel_lol_yx_ratio,
                        "sync-everything-global",
                    ) {
                        Ok(json) => {
                            if let Err(e) = write_profile_file(&settings_path, &json) {
                                errors.push(format!("RawAccel write: {e}"));
                            } else {
                                match apply_with_writer(&writer_exe, &settings_path) {
                                    Ok(msg) => messages.push(msg),
                                    Err(e) => errors.push(format!("RawAccel writer: {e}")),
                                }
                            }
                        }
                        Err(e) => errors.push(format!("RawAccel JSON: {e}")),
                    }
                }
                SyncMode::PerAppProfiles => {
                    let lol_path = dir.join("sync-everything-lol.json");
                    let def_path = dir.join("sync-everything-default.json");
                    let lol_json = build_or_patch_settings_json(
                        existing.as_deref(),
                        plan.rawaccel_lol_mult,
                        plan.rawaccel_lol_yx_ratio,
                        "sync-everything-lol",
                    );
                    let def_json = build_or_patch_settings_json(
                        existing.as_deref(),
                        1.0,
                        1.0,
                        "sync-everything-default",
                    );
                    match (lol_json, def_json) {
                        (Ok(lj), Ok(dj)) => {
                            if let Err(e) = write_profile_file(&lol_path, &lj) {
                                errors.push(format!("RawAccel LoL profile: {e}"));
                            } else if let Err(e) = write_profile_file(&def_path, &dj) {
                                errors.push(format!("RawAccel Default profile: {e}"));
                            } else {
                                messages.push(format!(
                                    "Профили RawAccel записаны в {}",
                                    dir.display()
                                ));
                            }
                        }
                        (Err(e), _) | (_, Err(e)) => errors.push(format!("RawAccel JSON: {e}")),
                    }
                }
                SyncMode::ManualNoRawAccel => {}
            }
        }

        if errors.is_empty() {
            let summary = if messages.is_empty() {
                "Укажи пути к конфигам CS2/LoL или папке RawAccel.".to_string()
            } else {
                messages.join("  |  ")
            };
            self.toast = Some((ToastKind::Ok, summary));
        } else {
            self.toast = Some((ToastKind::Err, errors.join("  |  ")));
        }
    }

    fn restore_all_backups(&mut self) {
        let mut ok = Vec::new();
        let mut err = Vec::new();

        for (label, raw) in [
            ("CS2", &self.settings.cs2_config_path),
            ("LoL", &self.settings.lol_config_path),
        ] {
            if !raw.trim().is_empty() {
                let p = PathBuf::from(raw.trim());
                match restore_backup(&p) {
                    Ok(_) => ok.push(label.to_string()),
                    Err(e) => err.push(format!("{label}: {e}")),
                }
            }
        }

        let ra_settings = self.resolved_rawaccel_dir().join("settings.json");
        if ra_settings.exists() {
            if restore_backup(&ra_settings).is_ok() {
                ok.push("RawAccel".to_string());
            }
        }

        if !err.is_empty() {
            self.toast = Some((ToastKind::Err, err.join(" | ")));
        } else if !ok.is_empty() {
            self.toast = Some((
                ToastKind::Ok,
                format!("Восстановлены бэкапы: {}", ok.join(", ")),
            ));
        } else {
            self.toast = Some((ToastKind::Err, "Резервные копии .bak не найдены.".to_string()));
        }
    }

    fn toggle_watcher(&mut self, plan: &SyncPlan) {
        if self.watcher.is_running() {
            self.watcher.stop();
            self.toast = Some((ToastKind::Ok, "Watcher остановлен.".to_string()));
            return;
        }

        let dir = self.resolved_rawaccel_dir();
        let lol_path = dir.join("sync-everything-lol.json");
        let def_path = dir.join("sync-everything-default.json");
        let writer_exe = dir.join("writer.exe");

        let lol_json = build_or_patch_settings_json(
            None,
            plan.rawaccel_lol_mult,
            plan.rawaccel_lol_yx_ratio,
            "sync-everything-lol",
        );
        let def_json = build_or_patch_settings_json(None, 1.0, 1.0, "sync-everything-default");

        match (lol_json, def_json) {
            (Ok(lj), Ok(dj)) => {
                if let Err(e) = write_profile_file(&lol_path, &lj)
                    .and_then(|_| write_profile_file(&def_path, &dj))
                {
                    self.toast = Some((ToastKind::Err, format!("Не удалось записать профили: {e}")));
                    return;
                }
                self.watcher.set_simulated_process(self.simulated_proc.clone());
                self.watcher.start(WatcherConfig {
                    writer_exe,
                    lol_profile_json: lol_path,
                    default_profile_json: def_path,
                    poll_interval_ms: 350,
                });
                self.toast = Some((ToastKind::Ok, "Watcher авто-профилей запущен.".to_string()));
            }
            (Err(e), _) | (_, Err(e)) => {
                self.toast = Some((ToastKind::Err, format!("RawAccel JSON: {e}")));
            }
        }
    }

    fn render_top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("SYNC EVERYTHING")
                    .size(20.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new("v0.1")
                    .size(12.0)
                    .color(ACCENT_CS2),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let platform_badge = if cfg!(target_os = "windows") {
                    ("Windows — прямой режим", ACCENT_OK)
                } else {
                    ("Linux — предпросмотр", ACCENT_LOL)
                };
                egui::Frame::new()
                    .fill(platform_badge.1.gamma_multiply(0.15))
                    .stroke(egui::Stroke::new(1.0_f32, platform_badge.1.gamma_multiply(0.6)))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new(platform_badge.0).size(11.5).color(platform_badge.1));
                    });
            });
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for mode in [
                SyncMode::GlobalRawAccel,
                SyncMode::PerAppProfiles,
                SyncMode::ManualNoRawAccel,
            ] {
                let selected = self.settings.sync_mode == mode;
                if ui.selectable_label(selected, mode.label_ru()).clicked() {
                    self.settings.sync_mode = mode;
                }
            }
        });
        ui.label(
            RichText::new(self.settings.sync_mode.description_ru())
                .size(12.0)
                .color(TEXT_MUTED),
        );
    }

    fn render_source_column(&mut self, ui: &mut Ui, plan: &SyncPlan) {
        theme::card_frame(ACCENT_CS2).show(ui, |ui| {
            ui.label(
                RichText::new("ЭТАЛОН (CS2)")
                    .size(13.0)
                    .strong()
                    .color(ACCENT_CS2),
            );
            ui.add_space(4.0);

            ui.label(RichText::new("Аппаратный DPI мыши").color(TEXT_MUTED).size(12.0));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.settings.dpi)
                        .speed(10.0)
                        .range(100.0..=16000.0)
                        .max_decimals(0),
                );
                for preset in [400.0, 800.0, 1600.0, 3200.0] {
                    let active = (self.settings.dpi - preset).abs() < 0.5;
                    if ui
                        .selectable_label(active, format!("{preset:.0}"))
                        .clicked()
                    {
                        self.settings.dpi = preset;
                    }
                }
            });

            ui.add_space(6.0);
            ui.label(RichText::new("Чувствительность в CS2").color(TEXT_MUTED).size(12.0));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.settings.cs2_sens)
                        .speed(0.01)
                        .range(0.05..=20.0)
                        .max_decimals(4),
                );
                ui.label(
                    RichText::new(format!(
                        "3D eDPI: {:.0}  |  {:.2} см/360°",
                        plan.conversion.breakdown.edpi_3d,
                        plan.conversion.breakdown.cm_per_360
                    ))
                    .size(12.0)
                    .color(TEXT_MUTED),
                );
            });

            ui.add_space(8.0);
            ui.label(RichText::new("Разрешение монитора").color(TEXT_MUTED).size(12.0));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.settings.monitor.width_px)
                        .range(640..=7680)
                        .prefix("W "),
                );
                ui.label("×");
                ui.add(
                    egui::DragValue::new(&mut self.settings.monitor.height_px)
                        .range(480..=4320)
                        .prefix("H "),
                );
            });
            ui.horizontal_wrapped(|ui| {
                for (label, m) in [
                    ("1080p", MonitorSpec::fhd_1080p()),
                    ("1440p", MonitorSpec::qhd_1440p()),
                    ("4K", MonitorSpec::uhd_4k()),
                ] {
                    if ui
                        .selectable_label(self.settings.monitor == m, label)
                        .clicked()
                    {
                        self.settings.monitor = m;
                    }
                }
            });

            ui.add_space(6.0);
            ui.label(RichText::new("Соотношение сторон CS2").color(TEXT_MUTED).size(12.0));
            ui.horizontal_wrapped(|ui| {
                for mode in [
                    AspectMode::Native16x9,
                    AspectMode::Stretched4x3,
                    AspectMode::BlackBars4x3,
                    AspectMode::Native16x10,
                ] {
                    if ui
                        .selectable_label(self.settings.aspect == mode, mode.label_ru())
                        .clicked()
                    {
                        self.settings.aspect = mode;
                    }
                }
            });

            ui.add_space(8.0);
            ui.label(
                RichText::new("Метод совпадения 3D → 2D (Monitor Distance)")
                    .color(TEXT_MUTED)
                    .size(12.0),
            );
            ui.horizontal_wrapped(|ui| {
                let presets = [
                    ("0% MDV (Центр)", MatchMethod::MdvPercent(0.0)),
                    ("75% MDV", MatchMethod::MdvPercent(75.0)),
                    ("100% MDV (Высота)", MatchMethod::MdvPercent(100.0)),
                    ("100% MDH (Ширина)", MatchMethod::MdhPercent(100.0)),
                ];
                for (label, m) in presets {
                    if ui
                        .selectable_label(self.settings.match_method == m, label)
                        .clicked()
                    {
                        self.settings.match_method = m;
                        match m {
                            MatchMethod::MdvPercent(p) => {
                                self.match_is_horizontal = false;
                                self.fine_match_pct = p;
                            }
                            MatchMethod::MdhPercent(p) => {
                                self.match_is_horizontal = true;
                                self.fine_match_pct = p;
                            }
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                let changed = ui
                    .add(egui::Slider::new(&mut self.fine_match_pct, 0.0..=100.0).suffix("%"))
                    .changed();
                let axis_changed = ui
                    .checkbox(&mut self.match_is_horizontal, "по ширине (MDH)")
                    .changed();
                if changed || axis_changed {
                    self.settings.match_method = if self.match_is_horizontal {
                        MatchMethod::MdhPercent(self.fine_match_pct)
                    } else {
                        MatchMethod::MdvPercent(self.fine_match_pct)
                    };
                }
            });

            ui.add_space(10.0);
            render_swipe_comparison(ui, plan);
        });
    }

    fn render_target_column(&mut self, ui: &mut Ui, plan: &SyncPlan) {
        // League of Legends Card
        theme::card_frame(ACCENT_LOL).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("LEAGUE OF LEGENDS")
                        .size(13.0)
                        .strong()
                        .color(ACCENT_LOL),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("MouseSpeed: {}", plan.lol_target_mouse_speed))
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                });
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Целевой 2D eDPI").size(11.5).color(TEXT_MUTED));
                    ui.label(
                        RichText::new(format!(
                            "{:.1} px/дюйм",
                            plan.conversion.target_2d_dpi_x
                        ))
                        .size(20.0)
                        .strong()
                        .color(ACCENT_LOL),
                    );
                });
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("RawAccel множитель").size(11.5).color(TEXT_MUTED));
                    ui.label(
                        RichText::new(format!(
                            "{:.4}×  (Y/X {:.2})",
                            plan.rawaccel_lol_mult, plan.rawaccel_lol_yx_ratio
                        ))
                        .size(16.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                    );
                });
            });

            if self.settings.sync_mode == SyncMode::ManualNoRawAccel {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Без RawAccel: шаг LoL {} (Win reg {}, ошибка {:+.1}%)  |  или ставь {:.0} DPI -> {} DPI (CS2 sens {:.4})",
                        plan.wps_fallback.step.lol_slider,
                        plan.wps_fallback.step.registry_value,
                        plan.wps_fallback.error_pct,
                        self.settings.dpi,
                        plan.hardware_dpi_fallback.recommended_dpi,
                        plan.hardware_dpi_fallback.recalculated_cs2_sens
                    ))
                    .size(11.5)
                    .color(ACCENT_LOL),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("PersistedSettings.json:").size(11.5).color(TEXT_MUTED));
                if ui.small_button("Найти").clicked() {
                    if let Some(p) = discover_lol_config() {
                        self.settings.lol_config_path = p.display().to_string();
                    } else {
                        self.toast = Some((
                            ToastKind::Err,
                            "LoL PersistedSettings.json не найден автоматически.".to_string(),
                        ));
                    }
                }
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.lol_config_path)
                    .desired_width(f32::INFINITY)
                    .hint_text(r"C:\Riot Games\League of Legends\Config\PersistedSettings.json"),
            );

            ui.add_space(4.0);
            egui::CollapsingHeader::new(
                RichText::new("Совет для низкой сенсы в LoL (камера как в Dota 2)")
                    .size(11.5)
                    .color(ACCENT_CS2),
            )
            .default_open(self.show_lol_tip)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "Чтобы не тянуть мышку до края экрана при ~288–335 eDPI, включи в LoL \
                        Mouse Button Drag Scroll (на среднюю кнопку мыши) — камера двигается \
                        перетаскиванием в любой точке экрана, плюс Space для возврата на чемпиона.",
                    )
                    .size(11.5)
                    .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(10.0);

        // CS2 Sync Card
        theme::card_frame(ACCENT_CS2).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("CS2 КОНФИГ")
                        .size(13.0)
                        .strong()
                        .color(ACCENT_CS2),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Valorant реф.: {:.4}", plan.valorant_ref_sens))
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                });
            });

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{:.4}", plan.cs2_target_sens))
                        .size(20.0)
                        .strong()
                        .color(ACCENT_CS2),
                );
                let note = if self.settings.sync_mode == SyncMode::GlobalRawAccel {
                    format!(
                        "= {:.4} / {:.4} (компенсация глобального RawAccel)",
                        self.settings.cs2_sens, plan.rawaccel_lol_mult
                    )
                } else {
                    "оригинальная сенса сохраняется 1-в-1".to_string()
                };
                ui.label(RichText::new(note).size(11.5).color(TEXT_MUTED));
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Конфиг CS2 (.vcfg / autoexec.cfg):").size(11.5).color(TEXT_MUTED));
                if ui.small_button("Найти").clicked() {
                    if let Some(p) = discover_cs2_configs().into_iter().next() {
                        self.settings.cs2_config_path = p.display().to_string();
                    } else {
                        self.toast = Some((
                            ToastKind::Err,
                            "Конфиг CS2 не найден автоматически.".to_string(),
                        ));
                    }
                }
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.cs2_config_path)
                    .desired_width(f32::INFINITY)
                    .hint_text(r"...\userdata\<id>\730\local\cfg\cs2_user_convars_0_slot0.vcfg"),
            );
        });

        ui.add_space(10.0);

        // RawAccel & Windows Card
        theme::card_frame(ACCENT_OK).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("RAWACCEL И WINDOWS DESKTOP")
                        .size(13.0)
                        .strong()
                        .color(ACCENT_OK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Рабочий стол: {:.0} eDPI",
                            self.settings.dpi * plan.rawaccel_desktop_mult
                        ))
                        .size(12.0)
                        .color(TEXT_PRIMARY),
                    );
                });
            });
            ui.label(
                RichText::new("Windows: скорость указателя 6/11, «Повышенная точность» выключена.")
                    .size(11.5)
                    .color(TEXT_MUTED),
            );

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Папка RawAccel (с writer.exe):").size(11.5).color(TEXT_MUTED));
                if ui.small_button("Найти").clicked() {
                    if let Some(ra) = discover_rawaccel() {
                        self.settings.rawaccel_dir = ra.dir.display().to_string();
                    } else {
                        self.toast = Some((
                            ToastKind::Err,
                            "RawAccel не найден (укажи папку вручную или используй профиль по умолчанию)."
                                .to_string(),
                        ));
                    }
                }
            });
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.rawaccel_dir)
                    .desired_width(f32::INFINITY)
                    .hint_text(r"C:\RawAccel (по умолчанию сохранит JSON в папку профилей)"),
            );

            if self.settings.sync_mode == SyncMode::PerAppProfiles {
                ui.add_space(6.0);
                ui.separator();
                let st = self.watcher.status();
                ui.horizontal(|ui| {
                    let btn_label = if st.running {
                        "Остановить watcher"
                    } else {
                        "Запустить watcher"
                    };
                    if ui.button(btn_label).clicked() {
                        self.toggle_watcher(plan);
                    }
                    let status_color = if st.running { ACCENT_OK } else { TEXT_MUTED };
                    ui.label(
                        RichText::new(if st.running {
                            format!("Активно: {}", st.active_target.label_ru())
                        } else {
                            "Остановлен".to_string()
                        })
                        .color(status_color)
                        .size(12.0),
                    );
                });

                #[cfg(not(target_os = "windows"))]
                {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Симуляция окна:").size(11.5).color(TEXT_MUTED));
                        for (label, proc_name) in [
                            ("Desktop", "explorer.exe"),
                            ("LoL", "League of Legends.exe"),
                            ("CS2", "cs2.exe"),
                        ] {
                            if ui
                                .selectable_label(self.simulated_proc == proc_name, label)
                                .clicked()
                            {
                                self.simulated_proc = proc_name.to_string();
                                self.watcher.set_simulated_process(proc_name);
                            }
                        }
                    });
                }

                if let Some(last) = st.last_applied_profile {
                    ui.label(RichText::new(last).size(11.0).color(TEXT_MUTED));
                }
                if let Some(err) = st.last_error {
                    ui.label(RichText::new(err).size(11.0).color(ACCENT_ERR));
                }
            }
        });
    }

    fn render_bottom_section(&mut self, ui: &mut Ui, plan: &SyncPlan) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Предпросмотр изменений").clicked() {
                self.build_preview(plan);
            }
            let apply_btn = egui::Button::new(
                RichText::new("Применить").strong().color(Color32::BLACK),
            )
            .fill(ACCENT_OK);
            if ui.add(apply_btn).clicked() {
                self.apply_plan(plan);
            }
            if ui.button("Восстановить бэкапы").clicked() {
                self.restore_all_backups();
            }
            if ui.button("Скопировать RawAccel JSON").clicked() {
                match build_or_patch_settings_json(
                    None,
                    plan.rawaccel_lol_mult,
                    plan.rawaccel_lol_yx_ratio,
                    "sync-everything",
                ) {
                    Ok(json) => {
                        ui.ctx().copy_text(json);
                        self.toast = Some((
                            ToastKind::Ok,
                            "RawAccel JSON скопирован в буфер обмена.".to_string(),
                        ));
                    }
                    Err(e) => {
                        self.toast = Some((ToastKind::Err, format!("Ошибка JSON: {e}")));
                    }
                }
            }
        });

        if let Some((kind, msg)) = &self.toast {
            ui.add_space(4.0);
            let color = match kind {
                ToastKind::Ok => ACCENT_OK,
                ToastKind::Err => ACCENT_ERR,
            };
            egui::Frame::new()
                .fill(color.gamma_multiply(0.14))
                .stroke(egui::Stroke::new(1.0_f32, color.gamma_multiply(0.55)))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new(msg).color(color).size(12.0));
                });
        }

        if !self.preview_lines.is_empty() {
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(theme::BG_CARD)
                .stroke(egui::Stroke::new(1.0_f32, BORDER))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.label(RichText::new("Предпросмотр изменений:").strong().size(12.0));
                    for line in &self.preview_lines {
                        ui.label(RichText::new(line).monospace().size(11.5).color(TEXT_MUTED));
                    }
                });
        }

        ui.add_space(6.0);
        let b = &plan.conversion.breakdown;
        egui::CollapsingHeader::new(
            RichText::new("Пошаговый расчёт (тики и математика)")
                .size(12.5)
                .color(TEXT_PRIMARY),
        )
        .default_open(self.show_breakdown)
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(theme::BG_CARD)
                .stroke(egui::Stroke::new(1.0_f32, BORDER))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    let rows = [
                        format!(
                            "1. 1 тик мыши в CS2 = yaw ({:.3}°) × sens ({:.4}) = {:.5}°/тик",
                            plan.conversion.source.yaw_deg,
                            plan.conversion.source.sens,
                            b.deg_per_count
                        ),
                        format!(
                            "2. 1 дюйм (2.54 см) = {:.0} × {:.5}° = {:.3}°/дюйм  (оборот 360° = {:.2} см)",
                            plan.conversion.source.dpi,
                            b.deg_per_count,
                            b.deg_per_inch,
                            b.cm_per_360
                        ),
                        format!(
                            "3. Проекция экрана: VFOV {:.2}°, HFOV {:.2}°, stretch_x = {:.4}",
                            b.vfov_deg, b.hfov_deg, b.stretch_x
                        ),
                        format!(
                            "4. Фокусное расстояние: f_v = {:.2} px/rad ({:.3} px/° в центре)",
                            b.focal_length_v_px, b.px_per_deg_center_v
                        ),
                        format!(
                            "5. Целевой 2D eDPI: X = {:.2}, Y = {:.2}  ->  RawAccel mult = {:.6}, Y/X = {:.4}",
                            plan.conversion.target_2d_dpi_x,
                            plan.conversion.target_2d_dpi_y,
                            plan.conversion.rawaccel_sens_mult,
                            plan.conversion.rawaccel_yx_ratio
                        ),
                        format!(
                            "6. Компенсация CS2 (Global): {:.4} / {:.6} = {:.4}",
                            plan.conversion.source.sens,
                            plan.conversion.rawaccel_sens_mult,
                            plan.conversion.compensated_3d_sens
                        ),
                    ];
                    for r in rows {
                        ui.label(RichText::new(r).monospace().size(11.5).color(TEXT_MUTED));
                    }
                });
        });
    }
}

fn render_swipe_comparison(ui: &mut Ui, plan: &SyncPlan) {
    let c = &plan.conversion;
    let max_px = c
        .px_per_5cm_default
        .max(c.px_per_5cm_synced)
        .max(c.px_per_5cm_3d_center)
        .max(1.0);

    ui.label(
        RichText::new("Сдвиг курсора / мира за 5 см движения руки")
            .size(11.5)
            .color(TEXT_MUTED),
    );

    let items = [
        ("Без синка (800 DPI)", c.px_per_5cm_default, Color32::from_rgb(120, 130, 150)),
        ("CS2 (центр экрана)", c.px_per_5cm_3d_center, ACCENT_CS2),
        ("LoL (синхрон.)", c.px_per_5cm_synced, ACCENT_LOL),
    ];

    let bar_height = 14.0;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), items.len() as f32 * 24.0 + 4.0),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);

    for (i, (label, px, color)) in items.iter().enumerate() {
        let y = rect.top() + i as f32 * 24.0 + 2.0;
        let label_width = 140.0;
        let bar_left = rect.left() + label_width;
        let bar_avail = (rect.right() - bar_left - 62.0).max(40.0);
        let frac = (*px / max_px).clamp(0.02, 1.0) as f32;

        painter.text(
            egui::pos2(rect.left(), y + bar_height * 0.5),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(11.0),
            TEXT_MUTED,
        );

        let bg_bar = egui::Rect::from_min_size(
            egui::pos2(bar_left, y),
            egui::vec2(bar_avail, bar_height),
        );
        painter.rect_filled(bg_bar, 4.0, theme::BG_INPUT);

        let fg_bar = egui::Rect::from_min_size(
            egui::pos2(bar_left, y),
            egui::vec2(bar_avail * frac, bar_height),
        );
        painter.rect_filled(fg_bar, 4.0, *color);

        painter.text(
            egui::pos2(rect.right(), y + bar_height * 0.5),
            egui::Align2::RIGHT_CENTER,
            format!("{px:.0} px"),
            egui::FontId::monospace(11.0),
            TEXT_PRIMARY,
        );
    }
}

impl eframe::App for SyncApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.watcher.is_running() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.render_top_bar(ui);
                ui.add_space(10.0);

                match self.current_plan() {
                    Ok(plan) => {
                        ui.columns(2, |cols| {
                            self.render_source_column(&mut cols[0], &plan);
                            self.render_target_column(&mut cols[1], &plan);
                        });
                        ui.add_space(12.0);
                        self.render_bottom_section(ui, &plan);
                    }
                    Err(e) => {
                        ui.colored_label(ACCENT_ERR, format!("Ошибка параметров: {e}"));
                    }
                }
            });
        });

        self.persist_if_changed();
    }
}
