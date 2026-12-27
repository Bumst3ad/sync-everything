use crate::math::{ConversionError, MatchMethod, Source3DInput, CS2_BASE_VFOV_DEG, CS2_YAW_DEG};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameId {
    Cs2,
    LeagueOfLegends,
    WindowsDesktop,
    Valorant,
    Dota2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameKind {
    Shooter3D,
    Cursor2D,
}

#[derive(Debug, Clone, Copy)]
pub struct GamePreset {
    pub id: GameId,
    pub name: &'static str,
    pub kind: GameKind,
    pub yaw_deg: Option<f64>,
    pub default_vfov_deg: Option<f64>,
    pub process_names: &'static [&'static str],
}

pub const PRESET_CS2: GamePreset = GamePreset {
    id: GameId::Cs2,
    name: "Counter-Strike 2",
    kind: GameKind::Shooter3D,
    yaw_deg: Some(CS2_YAW_DEG),
    default_vfov_deg: Some(CS2_BASE_VFOV_DEG),
    process_names: &["cs2.exe", "cs2"],
};

pub const PRESET_LOL: GamePreset = GamePreset {
    id: GameId::LeagueOfLegends,
    name: "League of Legends",
    kind: GameKind::Cursor2D,
    yaw_deg: None,
    default_vfov_deg: None,
    process_names: &["League of Legends.exe", "LeagueClientUx.exe"],
};

pub const PRESET_WINDOWS: GamePreset = GamePreset {
    id: GameId::WindowsDesktop,
    name: "Windows Desktop",
    kind: GameKind::Cursor2D,
    yaw_deg: None,
    default_vfov_deg: None,
    process_names: &["explorer.exe"],
};

/// Valorant: yaw = 0.07 deg/count, native HFOV 103° on 16:9 -> VFOV ≈ 70.5328°.
pub const PRESET_VALORANT: GamePreset = GamePreset {
    id: GameId::Valorant,
    name: "Valorant",
    kind: GameKind::Shooter3D,
    yaw_deg: Some(0.07),
    default_vfov_deg: Some(70.53279999999999),
    process_names: &["VALORANT-Win64-Shipping.exe"],
};

pub const PRESET_DOTA2: GamePreset = GamePreset {
    id: GameId::Dota2,
    name: "Dota 2",
    kind: GameKind::Cursor2D,
    yaw_deg: None,
    default_vfov_deg: None,
    process_names: &["dota2.exe", "dota2"],
};

pub fn all_presets() -> &'static [GamePreset] {
    &[
        PRESET_CS2,
        PRESET_LOL,
        PRESET_WINDOWS,
        PRESET_VALORANT,
        PRESET_DOTA2,
    ]
}

/// Converts a 3D source sensitivity into an equivalent sensitivity for another 3D game
/// using Monitor Distance matching (or identical cm/360° when `MatchMethod` matches yaw directly).
pub fn convert_3d_to_3d(
    source: Source3DInput,
    target_preset: &GamePreset,
    target_dpi: f64,
    method: MatchMethod,
) -> Result<f64, ConversionError> {
    source.validate()?;
    if !target_dpi.is_finite() || target_dpi <= 0.0 {
        return Err(ConversionError::InvalidDpi(target_dpi));
    }
    let target_yaw = target_preset.yaw_deg.unwrap_or(CS2_YAW_DEG);
    let target_vfov = target_preset.default_vfov_deg.unwrap_or(source.vfov_deg);

    let (render_aspect, _, _) = source.aspect.geometry(source.monitor)?;
    let src_tan_v = (source.vfov_deg.to_radians() / 2.0).tan();
    let dst_tan_v = (target_vfov.to_radians() / 2.0).tan();

    let (src_tan, dst_tan, pct) = match method {
        MatchMethod::MdvPercent(p) => (src_tan_v, dst_tan_v, (p / 100.0).clamp(0.0, 1.0)),
        MatchMethod::MdhPercent(p) => (
            src_tan_v * render_aspect,
            dst_tan_v * render_aspect,
            (p / 100.0).clamp(0.0, 1.0),
        ),
    };

    let scale = if pct <= 1e-6 {
        src_tan / dst_tan
    } else {
        let src_angle = (pct * src_tan).atan();
        let dst_angle = (pct * dst_tan).atan();
        dst_angle / src_angle
    };

    let src_deg_per_inch = source.dpi * source.yaw_deg * source.sens;
    let dst_deg_per_inch = src_deg_per_inch * scale;
    Ok(dst_deg_per_inch / (target_dpi * target_yaw))
}
