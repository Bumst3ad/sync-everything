use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::time::Duration;
use sync_core::{
    build_sync_plan, AspectMode, MatchMethod, MonitorSpec, Source3DInput, SyncMode, SyncPlan,
};
use sync_platform::backup::restore_backup;
use sync_platform::config_store::profiles_dir;
use sync_platform::cs2::{apply_cs2_patch, discover_cs2_configs, preview_cs2_patch};
use sync_platform::lol::{apply_lol_patch, discover_lol_config, preview_lol_patch};
use sync_platform::rawaccel::{
    apply_with_writer, build_or_patch_settings_json, discover_rawaccel, write_profile_file,
};
use sync_platform::watcher::{ProcessWatcher, WatcherConfig};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliAspect {
    #[value(name = "16:9")]
    Native16x9,
    #[value(name = "4:3-stretched")]
    Stretched4x3,
    #[value(name = "4:3-black-bars")]
    BlackBars4x3,
    #[value(name = "16:10")]
    Native16x10,
}

impl From<CliAspect> for AspectMode {
    fn from(value: CliAspect) -> Self {
        match value {
            CliAspect::Native16x9 => AspectMode::Native16x9,
            CliAspect::Stretched4x3 => AspectMode::Stretched4x3,
            CliAspect::BlackBars4x3 => AspectMode::BlackBars4x3,
            CliAspect::Native16x10 => AspectMode::Native16x10,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliMode {
    Global,
    PerApp,
    Manual,
}

impl From<CliMode> for SyncMode {
    fn from(value: CliMode) -> Self {
        match value {
            CliMode::Global => SyncMode::GlobalRawAccel,
            CliMode::PerApp => SyncMode::PerAppProfiles,
            CliMode::Manual => SyncMode::ManualNoRawAccel,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "sync-cli",
    about = "Convert and sync mouse sensitivity across CS2, League of Legends, and Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, clap::Args)]
struct CommonParams {
    #[arg(long, default_value_t = 800.0)]
    dpi: f64,
    #[arg(long, default_value_t = 1.3)]
    cs2_sens: f64,
    #[arg(long, default_value_t = 1920)]
    width: u32,
    #[arg(long, default_value_t = 1080)]
    height: u32,
    #[arg(long, value_enum, default_value_t = CliAspect::Native16x9)]
    aspect: CliAspect,
    #[arg(long, conflicts_with = "mdh")]
    mdv: Option<f64>,
    #[arg(long, conflicts_with = "mdv")]
    mdh: Option<f64>,
    #[arg(long, value_enum, default_value_t = CliMode::Global)]
    mode: CliMode,
}

impl CommonParams {
    fn build_plan(&self) -> Result<SyncPlan, String> {
        let method = if let Some(h) = self.mdh {
            MatchMethod::MdhPercent(h)
        } else {
            MatchMethod::MdvPercent(self.mdv.unwrap_or(0.0))
        };
        let src = Source3DInput::cs2(
            self.dpi,
            self.cs2_sens,
            MonitorSpec::new(self.width, self.height),
            self.aspect.into(),
        );
        build_sync_plan(src, method, self.mode.into()).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Calculate equivalent sensitivity across CS2, LoL, Windows, and Valorant.
    Calc {
        #[command(flatten)]
        params: CommonParams,
        /// Print step-by-step tick-level mathematical breakdown.
        #[arg(long)]
        breakdown: bool,
    },
    /// Generate/apply RawAccel profiles and patch CS2 / LoL config files.
    Apply {
        #[command(flatten)]
        params: CommonParams,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        cs2_config: Option<PathBuf>,
        #[arg(long)]
        lol_config: Option<PathBuf>,
        #[arg(long)]
        rawaccel_dir: Option<PathBuf>,
    },
    /// Run foreground watcher switching RawAccel profiles by active game window.
    Watch {
        #[command(flatten)]
        params: CommonParams,
        #[arg(long)]
        rawaccel_dir: Option<PathBuf>,
        #[arg(long, default_value_t = 350)]
        poll_ms: u64,
    },
    /// Restore `.sync-everything.bak` backups for CS2, LoL, or RawAccel configs.
    Restore {
        #[arg(long)]
        path: Vec<PathBuf>,
    },
}

fn print_plan(plan: &SyncPlan, breakdown: bool) {
    let c = &plan.conversion;
    let b = &c.breakdown;

    println!("=== Sync Everything ===");
    println!("Режим:        {}", plan.mode.label_ru());
    println!(
        "Эталон CS2:   DPI {:.0}, sens {:.4} (3D eDPI = {:.1}, cm/360° = {:.2} см)",
        c.source.dpi, c.source.sens, b.edpi_3d, b.cm_per_360
    );
    println!(
        "Монитор:      {}x{} ({})",
        c.source.monitor.width_px,
        c.source.monitor.height_px,
        c.source.aspect.label_ru()
    );
    println!("Метод матчинга: {}", c.method.short_label());
    println!();
    println!("--- Результаты ---");
    println!(
        "Целевой 2D eDPI (X/Y):  {:.2} / {:.2}",
        c.target_2d_dpi_x, c.target_2d_dpi_y
    );
    println!(
        "RawAccel Sens mult:     {:.4} (Y/X ratio: {:.4})",
        c.rawaccel_sens_mult, c.rawaccel_yx_ratio
    );
    println!(
        "CS2 целевая сенса:      {:.4}{}",
        plan.cs2_target_sens,
        if plan.mode == SyncMode::GlobalRawAccel {
            " (скомпенсировано под RawAccel)"
        } else {
            " (оригинал)"
        }
    );
    println!(
        "LoL ползунок MouseSpeed: {}",
        plan.lol_target_mouse_speed
    );
    println!(
        "Valorant референс sens: {:.4} (при DPI {:.0}, без RawAccel)",
        plan.valorant_ref_sens, c.source.dpi
    );
    println!();
    println!("--- Фоллбэк без RawAccel ---");
    println!(
        "Ближайший LoL/WPS шаг:  MouseSpeed {} (Win reg {}, mult {:.3}) -> {:.1} eDPI (ошибка {:+.1}%)",
        plan.wps_fallback.step.lol_slider,
        plan.wps_fallback.step.registry_value,
        plan.wps_fallback.step.multiplier,
        plan.wps_fallback.resulting_2d_dpi,
        plan.wps_fallback.error_pct
    );
    println!(
        "Ближайший хардварный DPI: {} (ошибка {:+.1}%, новая sens в CS2: {:.4})",
        plan.hardware_dpi_fallback.recommended_dpi,
        plan.hardware_dpi_fallback.error_pct,
        plan.hardware_dpi_fallback.recalculated_cs2_sens
    );

    if breakdown {
        println!();
        println!("--- Пошаговая математика (тики и проекция) ---");
        println!(
            "1) 1 тик мыши в CS2:       yaw ({:.3}°) × sens ({:.4}) = {:.5}°/тик",
            c.source.yaw_deg, c.source.sens, b.deg_per_count
        );
        println!(
            "2) 1 дюйм (2.54 см) руки:  DPI ({:.0}) × {:.5}° = {:.3}°/дюйм",
            c.source.dpi, b.deg_per_count, b.deg_per_inch
        );
        println!(
            "3) Оборот 360°:            360 / {:.3} × 2.54 = {:.2} см/360°",
            b.deg_per_inch, b.cm_per_360
        );
        println!(
            "4) Проекция экрана:        VFOV {:.2}°, HFOV {:.2}°, stretch_x {:.4}",
            b.vfov_deg, b.hfov_deg, b.stretch_x
        );
        println!(
            "5) Фокусное расстояние:    f_v = {:.2} px/rad ({:.3} px/° в центре)",
            b.focal_length_v_px, b.px_per_deg_center_v
        );
        if b.matched_angle_deg > 1e-6 {
            println!(
                "6) Точка совпадения:       угол {:.3}°, дистанция {:.1} px от центра",
                b.matched_angle_deg, b.matched_dist_px
            );
        } else {
            println!(
                "6) Точка совпадения:       центр экрана (0% MD): {:.3}°/дюйм × {:.3} px/° = {:.2} px/дюйм",
                b.deg_per_inch, b.px_per_deg_center_v, c.target_2d_dpi_y
            );
        }
        println!(
            "7) RawAccel множитель:     {:.2} / {:.0} = {:.6}",
            c.target_2d_dpi_x, c.source.dpi, c.rawaccel_sens_mult
        );
        println!(
            "8) Компенсация CS2:        {:.4} / {:.6} = {:.4}",
            c.source.sens, c.rawaccel_sens_mult, c.compensated_3d_sens
        );
    }
}

fn main() {
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::Calc { params, breakdown } => params.build_plan().map(|plan| {
            print_plan(&plan, breakdown);
        }),
        Commands::Apply {
            params,
            dry_run,
            cs2_config,
            lol_config,
            rawaccel_dir,
        } => (|| -> Result<(), String> {
            let plan = params.build_plan()?;
            print_plan(&plan, false);
            println!();

            let cs2_path = cs2_config.or_else(|| discover_cs2_configs().into_iter().next());
            let lol_path = lol_config.or_else(discover_lol_config);
            let ra_paths = discover_rawaccel();
            let ra_dir = rawaccel_dir.or_else(|| ra_paths.as_ref().map(|p| p.dir.clone()));

            if let Some(p) = cs2_path {
                let prev = preview_cs2_patch(&p, plan.cs2_target_sens).map_err(|e| e.to_string())?;
                println!(
                    "[CS2] {} | {:?} -> {}",
                    prev.path.display(),
                    prev.old_value,
                    prev.new_value
                );
                if !dry_run {
                    apply_cs2_patch(&p, plan.cs2_target_sens).map_err(|e| e.to_string())?;
                }
            } else {
                println!("[CS2] Конфиг не найден (укажи --cs2-config).");
            }

            if let Some(p) = lol_path {
                let prev =
                    preview_lol_patch(&p, plan.lol_target_mouse_speed).map_err(|e| e.to_string())?;
                println!(
                    "[LoL] {} | {:?} -> {}",
                    prev.path.display(),
                    prev.old_value,
                    prev.new_value
                );
                if !dry_run {
                    apply_lol_patch(&p, plan.lol_target_mouse_speed).map_err(|e| e.to_string())?;
                }
            } else {
                println!("[LoL] PersistedSettings.json не найден (укажи --lol-config).");
            }

            if plan.mode != SyncMode::ManualNoRawAccel {
                let target_dir = ra_dir.unwrap_or_else(profiles_dir);
                let lol_json_path = target_dir.join("sync-everything-lol.json");
                let settings_path = target_dir.join("settings.json");
                let writer_exe = target_dir.join("writer.exe");

                let existing = std::fs::read_to_string(&settings_path).ok();
                let lol_json = build_or_patch_settings_json(
                    existing.as_deref(),
                    plan.rawaccel_lol_mult,
                    plan.rawaccel_lol_yx_ratio,
                    "sync-everything-lol",
                )
                .map_err(|e| e.to_string())?;

                println!(
                    "[RawAccel] {} (mult {:.4}, y/x {:.4})",
                    lol_json_path.display(),
                    plan.rawaccel_lol_mult,
                    plan.rawaccel_lol_yx_ratio
                );

                if !dry_run {
                    match plan.mode {
                        SyncMode::GlobalRawAccel => {
                            write_profile_file(&settings_path, &lol_json)
                                .map_err(|e| e.to_string())?;
                            let msg = apply_with_writer(&writer_exe, &settings_path)
                                .map_err(|e| e.to_string())?;
                            println!("{msg}");
                        }
                        SyncMode::PerAppProfiles => {
                            let default_json = build_or_patch_settings_json(
                                existing.as_deref(),
                                1.0,
                                1.0,
                                "sync-everything-default",
                            )
                            .map_err(|e| e.to_string())?;
                            let def_path = target_dir.join("sync-everything-default.json");
                            write_profile_file(&lol_json_path, &lol_json)
                                .map_err(|e| e.to_string())?;
                            write_profile_file(&def_path, &default_json)
                                .map_err(|e| e.to_string())?;
                            println!(
                                "Профили сохранены: {} и {}",
                                lol_json_path.display(),
                                def_path.display()
                            );
                        }
                        SyncMode::ManualNoRawAccel => {}
                    }
                }
            }

            if dry_run {
                println!("\n(Режим --dry-run: файлы не изменялись.)");
            }
            Ok(())
        })(),
        Commands::Watch {
            params,
            rawaccel_dir,
            poll_ms,
        } => (|| -> Result<(), String> {
            let plan = params.build_plan()?;
            let dir = rawaccel_dir
                .or_else(|| discover_rawaccel().map(|p| p.dir))
                .unwrap_or_else(profiles_dir);
            let writer_exe = dir.join("writer.exe");
            let lol_profile = dir.join("sync-everything-lol.json");
            let default_profile = dir.join("sync-everything-default.json");

            let lol_json = build_or_patch_settings_json(
                None,
                plan.rawaccel_lol_mult,
                plan.rawaccel_lol_yx_ratio,
                "sync-everything-lol",
            )
            .map_err(|e| e.to_string())?;
            let def_json = build_or_patch_settings_json(None, 1.0, 1.0, "sync-everything-default")
                .map_err(|e| e.to_string())?;

            write_profile_file(&lol_profile, &lol_json).map_err(|e| e.to_string())?;
            write_profile_file(&default_profile, &def_json).map_err(|e| e.to_string())?;

            let mut watcher = ProcessWatcher::new();
            watcher.start(WatcherConfig {
                writer_exe,
                lol_profile_json: lol_profile,
                default_profile_json: default_profile,
                poll_interval_ms: poll_ms,
            });
            println!("Watcher запущен (Ctrl+C для остановки)...");
            let mut prev_proc = String::new();
            loop {
                let st = watcher.status();
                if st.active_process != prev_proc {
                    prev_proc = st.active_process.clone();
                    println!(
                        "Активное окно: {} -> {}",
                        st.active_process,
                        st.active_target.label_ru()
                    );
                }
                std::thread::sleep(Duration::from_millis(poll_ms.max(200)));
            }
        })(),
        Commands::Restore { path } => (|| -> Result<(), String> {
            if path.is_empty() {
                return Err("Укажи хотя бы один файл через --path <file>".to_string());
            }
            for p in path {
                let bak = restore_backup(&p).map_err(|e| e.to_string())?;
                println!("Восстановлен {} из {}", p.display(), bak.display());
            }
            Ok(())
        })(),
    };

    if let Err(err) = res {
        eprintln!("Ошибка: {err}");
        std::process::exit(1);
    }
}
