pub mod games;
pub mod math;
pub mod plan;
pub mod windows_lol;

pub use games::{convert_3d_to_3d, GameId, GameKind, GamePreset};
pub use math::{
    convert_3d_to_2d, AspectMode, ConversionError, ConversionResult, MatchMethod, MathBreakdown,
    MonitorSpec, Source3DInput, CS2_BASE_VFOV_DEG, CS2_YAW_DEG,
};
pub use plan::{build_sync_plan, SyncMode, SyncPlan};
pub use windows_lol::{
    nearest_hardware_dpi, nearest_wps_step, lol_slider_table, wps_table, HardwareDpiRecommendation,
    LolSliderStep, WpsRecommendation, WpsStep,
};
