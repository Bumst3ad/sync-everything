use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use thiserror::Error;

/// Source 2 / CS2 default angular yaw per mouse count (degrees/count).
pub const CS2_YAW_DEG: f64 = 0.022;

/// CS2 vertical FOV in degrees for 4:3 base projection (2 * atan(3/4)).
pub const CS2_BASE_VFOV_DEG: f64 = 73.73979529168804;

/// Millimeters/centimeters conversion constant.
pub const CM_PER_INCH: f64 = 2.54;

#[derive(Debug, Error)]
pub enum ConversionError {
    #[error("DPI must be finite and greater than 0 (got {0})")]
    InvalidDpi(f64),
    #[error("Sensitivity must be finite and greater than 0 (got {0})")]
    InvalidSensitivity(f64),
    #[error("Yaw must be finite and greater than 0 (got {0})")]
    InvalidYaw(f64),
    #[error("Vertical FOV must be strictly between 1° and 179° (got {0})")]
    InvalidVfov(f64),
    #[error("Monitor resolution must be greater than 0 (got {0}x{1})")]
    InvalidMonitor(u32, u32),
    #[error("Render aspect ratio must be finite and greater than 0 (got {0})")]
    InvalidAspect(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorSpec {
    pub width_px: u32,
    pub height_px: u32,
}

impl MonitorSpec {
    pub fn new(width_px: u32, height_px: u32) -> Self {
        Self {
            width_px,
            height_px,
        }
    }

    pub fn fhd_1080p() -> Self {
        Self::new(1920, 1080)
    }

    pub fn qhd_1440p() -> Self {
        Self::new(2560, 1440)
    }

    pub fn uhd_4k() -> Self {
        Self::new(3840, 2160)
    }

    pub fn aspect_ratio(&self) -> f64 {
        self.width_px as f64 / self.height_px as f64
    }
}

impl Default for MonitorSpec {
    fn default() -> Self {
        Self::fhd_1080p()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AspectMode {
    Native16x9,
    Stretched4x3,
    BlackBars4x3,
    Native16x10,
    Custom { render_aspect: f64, stretched: bool },
}

impl AspectMode {
    pub fn label_ru(&self) -> &'static str {
        match self {
            AspectMode::Native16x9 => "16:9 Native",
            AspectMode::Stretched4x3 => "4:3 Stretched",
            AspectMode::BlackBars4x3 => "4:3 Black Bars",
            AspectMode::Native16x10 => "16:10 Native",
            AspectMode::Custom { stretched: true, .. } => "Custom (Stretched)",
            AspectMode::Custom { stretched: false, .. } => "Custom (Native)",
        }
    }

    /// Returns `(render_aspect, stretch_x, active_width_px)` for a given monitor.
    pub fn geometry(&self, monitor: MonitorSpec) -> Result<(f64, f64, f64), ConversionError> {
        let monitor_aspect = monitor.aspect_ratio();
        let w = monitor.width_px as f64;
        let h = monitor.height_px as f64;

        match *self {
            AspectMode::Native16x9 | AspectMode::Native16x10 => Ok((monitor_aspect, 1.0, w)),
            AspectMode::Stretched4x3 => {
                let render_aspect = 4.0 / 3.0;
                let stretch_x = monitor_aspect / render_aspect;
                Ok((render_aspect, stretch_x, w))
            }
            AspectMode::BlackBars4x3 => {
                let render_aspect = 4.0 / 3.0;
                let active_width = (h * render_aspect).min(w);
                Ok((render_aspect, 1.0, active_width))
            }
            AspectMode::Custom {
                render_aspect,
                stretched,
            } => {
                if !render_aspect.is_finite() || render_aspect <= 0.0 {
                    return Err(ConversionError::InvalidAspect(render_aspect));
                }
                if stretched {
                    Ok((render_aspect, monitor_aspect / render_aspect, w))
                } else {
                    Ok((render_aspect, 1.0, (h * render_aspect).min(w)))
                }
            }
        }
    }
}

impl Default for AspectMode {
    fn default() -> Self {
        Self::Native16x9
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum MatchMethod {
    MdvPercent(f64),
    MdhPercent(f64),
}

impl MatchMethod {
    pub fn short_label(&self) -> String {
        match *self {
            MatchMethod::MdvPercent(p) => {
                if p.abs() <= 1e-6 {
                    "0% MDV (центр / трекинг)".to_string()
                } else {
                    format!("{:.0}% MDV (вертикаль)", p)
                }
            }
            MatchMethod::MdhPercent(p) => {
                if p.abs() <= 1e-6 {
                    "0% MDH (центр / трекинг)".to_string()
                } else {
                    format!("{:.0}% MDH (горизонталь)", p)
                }
            }
        }
    }
}

impl Default for MatchMethod {
    fn default() -> Self {
        Self::MdvPercent(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Source3DInput {
    pub dpi: f64,
    pub sens: f64,
    pub yaw_deg: f64,
    pub vfov_deg: f64,
    pub monitor: MonitorSpec,
    pub aspect: AspectMode,
}

impl Source3DInput {
    pub fn cs2(dpi: f64, sens: f64, monitor: MonitorSpec, aspect: AspectMode) -> Self {
        Self {
            dpi,
            sens,
            yaw_deg: CS2_YAW_DEG,
            vfov_deg: CS2_BASE_VFOV_DEG,
            monitor,
            aspect,
        }
    }

    pub fn validate(&self) -> Result<(), ConversionError> {
        if !self.dpi.is_finite() || self.dpi <= 0.0 {
            return Err(ConversionError::InvalidDpi(self.dpi));
        }
        if !self.sens.is_finite() || self.sens <= 0.0 {
            return Err(ConversionError::InvalidSensitivity(self.sens));
        }
        if !self.yaw_deg.is_finite() || self.yaw_deg <= 0.0 {
            return Err(ConversionError::InvalidYaw(self.yaw_deg));
        }
        if !self.vfov_deg.is_finite() || self.vfov_deg <= 1.0 || self.vfov_deg >= 179.0 {
            return Err(ConversionError::InvalidVfov(self.vfov_deg));
        }
        if self.monitor.width_px == 0 || self.monitor.height_px == 0 {
            return Err(ConversionError::InvalidMonitor(
                self.monitor.width_px,
                self.monitor.height_px,
            ));
        }
        let _ = self.aspect.geometry(self.monitor)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MathBreakdown {
    pub deg_per_count: f64,
    pub deg_per_inch: f64,
    pub cm_per_360: f64,
    pub edpi_3d: f64,
    pub render_aspect: f64,
    pub stretch_x: f64,
    pub active_width_px: f64,
    pub vfov_deg: f64,
    pub hfov_deg: f64,
    pub focal_length_v_px: f64,
    pub focal_length_h_px: f64,
    pub px_per_deg_center_v: f64,
    pub px_per_deg_center_h: f64,
    pub matched_angle_deg: f64,
    pub matched_dist_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConversionResult {
    pub source: Source3DInput,
    pub method: MatchMethod,
    pub breakdown: MathBreakdown,
    pub target_2d_dpi_x: f64,
    pub target_2d_dpi_y: f64,
    /// RawAccel `Sens multiplier` so hardware DPI produces `target_2d_dpi_x`.
    pub rawaccel_sens_mult: f64,
    /// RawAccel `Y/X output DPI ratio` (= 1.0 for native/black bars, 0.75 for 4:3 stretched on 16:9).
    pub rawaccel_yx_ratio: f64,
    /// Compensated 3D sensitivity if `rawaccel_sens_mult` is active globally.
    pub compensated_3d_sens: f64,
    /// Pixels moved per 5 cm hand swipe in 2D (synced).
    pub px_per_5cm_synced: f64,
    /// Pixels moved per 5 cm hand swipe at raw hardware DPI (Windows 6/11, LoL 50).
    pub px_per_5cm_default: f64,
    /// Center-screen 3D world pixels passing under the crosshair per 5 cm hand swipe.
    pub px_per_5cm_3d_center: f64,
}

pub fn convert_3d_to_2d(
    source: Source3DInput,
    method: MatchMethod,
) -> Result<ConversionResult, ConversionError> {
    source.validate()?;

    let (render_aspect, stretch_x, active_width_px) = source.aspect.geometry(source.monitor)?;
    let h = source.monitor.height_px as f64;

    let deg_per_count = source.yaw_deg * source.sens;
    let deg_per_inch = source.dpi * deg_per_count;
    let cm_per_360 = (360.0 / deg_per_inch) * CM_PER_INCH;
    let edpi_3d = source.dpi * source.sens;

    let vfov_rad = source.vfov_deg.to_radians();
    let tan_half_v = (vfov_rad / 2.0).tan();
    let focal_length_v_px = (h / 2.0) / tan_half_v;

    let tan_half_h = render_aspect * tan_half_v;
    let hfov_deg = (2.0 * tan_half_h.atan()).to_degrees();
    let focal_length_h_px = (active_width_px / 2.0) / tan_half_h;

    let px_per_deg_center_v = focal_length_v_px * (PI / 180.0);
    let px_per_deg_center_h = focal_length_h_px * (PI / 180.0);

    let (target_2d_dpi_x, target_2d_dpi_y, matched_angle_deg, matched_dist_px) = match method {
        MatchMethod::MdvPercent(pct) => {
            let p = (pct / 100.0).clamp(0.0, 1.0);
            if p <= 1e-6 {
                let y = deg_per_inch * px_per_deg_center_v;
                let x = y * stretch_x;
                (x, y, 0.0, 0.0)
            } else {
                let theta_deg = (p * tan_half_v).atan().to_degrees();
                let dist_px = p * (h / 2.0);
                let y = dist_px * deg_per_inch / theta_deg;
                let x = y * stretch_x;
                (x, y, theta_deg, dist_px)
            }
        }
        MatchMethod::MdhPercent(pct) => {
            let p = (pct / 100.0).clamp(0.0, 1.0);
            if p <= 1e-6 {
                let x = deg_per_inch * px_per_deg_center_h;
                let y = x / stretch_x;
                (x, y, 0.0, 0.0)
            } else {
                let theta_deg = (p * tan_half_h).atan().to_degrees();
                let dist_px = p * (active_width_px / 2.0);
                let x = dist_px * deg_per_inch / theta_deg;
                let y = x / stretch_x;
                (x, y, theta_deg, dist_px)
            }
        }
    };

    let rawaccel_sens_mult = target_2d_dpi_x / source.dpi;
    let rawaccel_yx_ratio = target_2d_dpi_y / target_2d_dpi_x;
    let compensated_3d_sens = source.sens / rawaccel_sens_mult;

    let inches_in_5cm = 5.0 / CM_PER_INCH;
    let px_per_5cm_synced = target_2d_dpi_x * inches_in_5cm;
    let px_per_5cm_default = source.dpi * inches_in_5cm;
    let px_per_5cm_3d_center = (deg_per_inch * px_per_deg_center_h) * inches_in_5cm;

    Ok(ConversionResult {
        source,
        method,
        breakdown: MathBreakdown {
            deg_per_count,
            deg_per_inch,
            cm_per_360,
            edpi_3d,
            render_aspect,
            stretch_x,
            active_width_px,
            vfov_deg: source.vfov_deg,
            hfov_deg,
            focal_length_v_px,
            focal_length_h_px,
            px_per_deg_center_v,
            px_per_deg_center_h,
            matched_angle_deg,
            matched_dist_px,
        },
        target_2d_dpi_x,
        target_2d_dpi_y,
        rawaccel_sens_mult,
        rawaccel_yx_ratio,
        compensated_3d_sens,
        px_per_5cm_synced,
        px_per_5cm_default,
        px_per_5cm_3d_center,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, eps: f64) {
        assert!(
            (a - b).abs() <= eps,
            "expected {a} ≈ {b} (diff = {}, eps = {eps})",
            (a - b).abs()
        );
    }

    #[test]
    fn cs2_1080p_reference_values() {
        let src = Source3DInput::cs2(800.0, 1.3, MonitorSpec::fhd_1080p(), AspectMode::Native16x9);

        let mdv0 = convert_3d_to_2d(src, MatchMethod::MdvPercent(0.0)).unwrap();
        approx(mdv0.breakdown.cm_per_360, 39.9615, 0.01);
        approx(mdv0.target_2d_dpi_x, 287.52, 0.1);
        approx(mdv0.target_2d_dpi_y, 287.52, 0.1);
        approx(mdv0.rawaccel_sens_mult, 0.3594, 0.001);
        approx(mdv0.rawaccel_yx_ratio, 1.0, 1e-6);

        let mdv100 = convert_3d_to_2d(src, MatchMethod::MdvPercent(100.0)).unwrap();
        approx(mdv100.target_2d_dpi_x, 335.12, 0.1);
        approx(mdv100.rawaccel_sens_mult, 0.4189, 0.001);

        let mdh100 = convert_3d_to_2d(src, MatchMethod::MdhPercent(100.0)).unwrap();
        approx(mdh100.target_2d_dpi_x, 413.45, 0.1);
        approx(mdh100.rawaccel_sens_mult, 0.5168, 0.001);
    }

    #[test]
    fn mdv0_equals_mdh0_for_native_aspect() {
        let src = Source3DInput::cs2(800.0, 1.3, MonitorSpec::fhd_1080p(), AspectMode::Native16x9);
        let mdv0 = convert_3d_to_2d(src, MatchMethod::MdvPercent(0.0)).unwrap();
        let mdh0 = convert_3d_to_2d(src, MatchMethod::MdhPercent(0.0)).unwrap();
        approx(mdv0.target_2d_dpi_x, mdh0.target_2d_dpi_x, 1e-6);
        approx(mdv0.target_2d_dpi_y, mdh0.target_2d_dpi_y, 1e-6);
    }

    #[test]
    fn qhd_1440p_scales_linearly_with_height() {
        let fhd = convert_3d_to_2d(
            Source3DInput::cs2(800.0, 1.3, MonitorSpec::fhd_1080p(), AspectMode::Native16x9),
            MatchMethod::MdvPercent(0.0),
        )
        .unwrap();
        let qhd = convert_3d_to_2d(
            Source3DInput::cs2(800.0, 1.3, MonitorSpec::qhd_1440p(), AspectMode::Native16x9),
            MatchMethod::MdvPercent(0.0),
        )
        .unwrap();
        approx(qhd.target_2d_dpi_x / fhd.target_2d_dpi_x, 1440.0 / 1080.0, 1e-6);
    }

    #[test]
    fn stretched_4x3_on_16x9_sets_yx_ratio_075() {
        let res = convert_3d_to_2d(
            Source3DInput::cs2(800.0, 1.3, MonitorSpec::fhd_1080p(), AspectMode::Stretched4x3),
            MatchMethod::MdvPercent(0.0),
        )
        .unwrap();
        approx(res.breakdown.stretch_x, 4.0 / 3.0, 1e-6);
        approx(res.rawaccel_yx_ratio, 0.75, 1e-6);
        approx(res.target_2d_dpi_x / res.target_2d_dpi_y, 4.0 / 3.0, 1e-6);
    }

    #[test]
    fn global_rawaccel_compensation_preserves_cm360() {
        let src = Source3DInput::cs2(800.0, 1.3, MonitorSpec::fhd_1080p(), AspectMode::Native16x9);
        let res = convert_3d_to_2d(src, MatchMethod::MdvPercent(0.0)).unwrap();
        let effective_dpi = src.dpi * res.rawaccel_sens_mult;
        let compensated = Source3DInput::cs2(
            effective_dpi,
            res.compensated_3d_sens,
            MonitorSpec::fhd_1080p(),
            AspectMode::Native16x9,
        );
        let res2 = convert_3d_to_2d(compensated, MatchMethod::MdvPercent(0.0)).unwrap();
        approx(res.breakdown.cm_per_360, res2.breakdown.cm_per_360, 1e-9);
        approx(res.breakdown.edpi_3d, res2.breakdown.edpi_3d, 1e-9);
    }

    #[test]
    fn rejects_invalid_inputs() {
        assert!(convert_3d_to_2d(
            Source3DInput::cs2(0.0, 1.3, MonitorSpec::fhd_1080p(), AspectMode::Native16x9),
            MatchMethod::MdvPercent(0.0)
        )
        .is_err());
        assert!(convert_3d_to_2d(
            Source3DInput::cs2(800.0, -1.0, MonitorSpec::fhd_1080p(), AspectMode::Native16x9),
            MatchMethod::MdvPercent(0.0)
        )
        .is_err());
        assert!(convert_3d_to_2d(
            Source3DInput::cs2(800.0, 1.3, MonitorSpec::new(0, 1080), AspectMode::Native16x9),
            MatchMethod::MdvPercent(0.0)
        )
        .is_err());
    }
}
