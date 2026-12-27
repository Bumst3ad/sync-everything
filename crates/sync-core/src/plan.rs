use crate::games::{convert_3d_to_3d, PRESET_VALORANT};
use crate::math::{convert_3d_to_2d, ConversionError, ConversionResult, MatchMethod, Source3DInput};
use crate::windows_lol::{
    nearest_hardware_dpi, nearest_wps_step, HardwareDpiRecommendation, WpsRecommendation,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncMode {
    /// Global RawAccel multiplier so Windows & LoL (slider 50) get exact 2D eDPI,
    /// while CS2 config is patched with compensated sensitivity (`orig_sens / mult`).
    GlobalRawAccel,
    /// Background watcher switches RawAccel profile per active window (`mult` for LoL, `1.0` for CS2/Desktop).
    PerAppProfiles,
    /// Fallback without RawAccel: recommends nearest LoL/WPS slider and hardware DPI step.
    ManualNoRawAccel,
}

impl SyncMode {
    pub fn label_ru(&self) -> &'static str {
        match self {
            SyncMode::GlobalRawAccel => "Везде одинаково (RawAccel)",
            SyncMode::PerAppProfiles => "Авто-профили по играм",
            SyncMode::ManualNoRawAccel => "Без RawAccel (ручной)",
        }
    }

    pub fn description_ru(&self) -> &'static str {
        match self {
            SyncMode::GlobalRawAccel => {
                "Один постоянный множитель RawAccel для Windows и LoL + компенсация сенсы в конфиге CS2."
            }
            SyncMode::PerAppProfiles => {
                "На рабочем столе и в CS2 обычный множитель 1.0, в LoL автоматически включается точный множитель."
            }
            SyncMode::ManualNoRawAccel => {
                "Без драйвера: подбор ближайшего шага ползунка LoL/Windows или аппаратного DPI мыши."
            }
        }
    }
}

impl Default for SyncMode {
    fn default() -> Self {
        Self::GlobalRawAccel
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncPlan {
    pub mode: SyncMode,
    pub conversion: ConversionResult,
    /// Sensitivity that should be written to CS2 config for the active mode.
    pub cs2_target_sens: f64,
    /// LoL `MouseSpeed` slider value (0..=100, step 5) to write into `PersistedSettings.json`.
    pub lol_target_mouse_speed: i32,
    /// RawAccel multiplier for League of Legends.
    pub rawaccel_lol_mult: f64,
    /// RawAccel Y/X ratio for League of Legends.
    pub rawaccel_lol_yx_ratio: f64,
    /// RawAccel multiplier for Windows Desktop.
    pub rawaccel_desktop_mult: f64,
    /// RawAccel Y/X ratio for Windows Desktop.
    pub rawaccel_desktop_yx_ratio: f64,
    /// Reference Valorant sensitivity at the same hardware DPI (if RawAccel isn't scaling it).
    pub valorant_ref_sens: f64,
    /// Nearest Windows / LoL slider recommendation without RawAccel.
    pub wps_fallback: WpsRecommendation,
    /// Nearest hardware DPI (step 50) recommendation without RawAccel.
    pub hardware_dpi_fallback: HardwareDpiRecommendation,
}

pub fn build_sync_plan(
    source: Source3DInput,
    method: MatchMethod,
    mode: SyncMode,
) -> Result<SyncPlan, ConversionError> {
    let conversion = convert_3d_to_2d(source, method)?;
    let wps_fallback = nearest_wps_step(source.dpi, conversion.target_2d_dpi_x);
    let hardware_dpi_fallback =
        nearest_hardware_dpi(conversion.target_2d_dpi_x, 50, source.dpi, source.sens);
    let valorant_ref_sens = convert_3d_to_3d(source, &PRESET_VALORANT, source.dpi, method)?;

    let (
        cs2_target_sens,
        lol_target_mouse_speed,
        rawaccel_lol_mult,
        rawaccel_lol_yx_ratio,
        rawaccel_desktop_mult,
        rawaccel_desktop_yx_ratio,
    ) = match mode {
        SyncMode::GlobalRawAccel => (
            conversion.compensated_3d_sens,
            50,
            conversion.rawaccel_sens_mult,
            conversion.rawaccel_yx_ratio,
            conversion.rawaccel_sens_mult,
            conversion.rawaccel_yx_ratio,
        ),
        SyncMode::PerAppProfiles => (
            source.sens,
            50,
            conversion.rawaccel_sens_mult,
            conversion.rawaccel_yx_ratio,
            1.0,
            1.0,
        ),
        SyncMode::ManualNoRawAccel => (
            source.sens,
            wps_fallback.step.lol_slider,
            1.0,
            1.0,
            1.0,
            1.0,
        ),
    };

    Ok(SyncPlan {
        mode,
        conversion,
        cs2_target_sens,
        lol_target_mouse_speed,
        rawaccel_lol_mult,
        rawaccel_lol_yx_ratio,
        rawaccel_desktop_mult,
        rawaccel_desktop_yx_ratio,
        valorant_ref_sens,
        wps_fallback,
        hardware_dpi_fallback,
    })
}
