use serde::{Deserialize, Serialize};

/// Windows `MouseSensitivity` registry value (1..=20) mapped to its exact pointer speed multiplier.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WpsStep {
    /// Registry value `HKCU\Control Panel\Mouse\MouseSensitivity` (1..=20).
    pub registry_value: u8,
    /// Control Panel notch (1/11..=11/11) if this registry value lands directly on a UI notch.
    pub notch_11: Option<u8>,
    /// Approximate League of Legends `MouseSpeed` slider (0..=100, step 5).
    /// Note: LoL writes `MouseSpeed` to `PersistedSettings.json` and interacts with Windows pointer speed,
    /// which is why RawAccel + LoL at 50 + Windows 6/11 is strictly more accurate.
    pub lol_slider: i32,
    /// Linear multiplier applied to raw mouse counts.
    pub multiplier: f64,
}

/// League of Legends slider step mapped to the corresponding Windows pointer speed multiplier.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LolSliderStep {
    pub slider: i32,
    pub registry_value: u8,
    pub multiplier: f64,
}

const WPS_TABLE: [WpsStep; 20] = [
    WpsStep { registry_value: 1,  notch_11: Some(1),  lol_slider: 5,   multiplier: 0.03125 },
    WpsStep { registry_value: 2,  notch_11: Some(2),  lol_slider: 10,  multiplier: 0.0625  },
    WpsStep { registry_value: 3,  notch_11: None,     lol_slider: 15,  multiplier: 0.125   },
    WpsStep { registry_value: 4,  notch_11: Some(3),  lol_slider: 20,  multiplier: 0.25    },
    WpsStep { registry_value: 5,  notch_11: None,     lol_slider: 25,  multiplier: 0.375   },
    WpsStep { registry_value: 6,  notch_11: Some(4),  lol_slider: 30,  multiplier: 0.5     },
    WpsStep { registry_value: 7,  notch_11: None,     lol_slider: 35,  multiplier: 0.625   },
    WpsStep { registry_value: 8,  notch_11: Some(5),  lol_slider: 40,  multiplier: 0.75    },
    WpsStep { registry_value: 9,  notch_11: None,     lol_slider: 45,  multiplier: 0.875   },
    WpsStep { registry_value: 10, notch_11: Some(6),  lol_slider: 50,  multiplier: 1.0     },
    WpsStep { registry_value: 11, notch_11: None,     lol_slider: 55,  multiplier: 1.25    },
    WpsStep { registry_value: 12, notch_11: Some(7),  lol_slider: 60,  multiplier: 1.5     },
    WpsStep { registry_value: 13, notch_11: None,     lol_slider: 65,  multiplier: 1.75    },
    WpsStep { registry_value: 14, notch_11: Some(8),  lol_slider: 70,  multiplier: 2.0     },
    WpsStep { registry_value: 15, notch_11: None,     lol_slider: 75,  multiplier: 2.25    },
    WpsStep { registry_value: 16, notch_11: Some(9),  lol_slider: 80,  multiplier: 2.5     },
    WpsStep { registry_value: 17, notch_11: None,     lol_slider: 85,  multiplier: 2.75    },
    WpsStep { registry_value: 18, notch_11: Some(10), lol_slider: 90,  multiplier: 3.0     },
    WpsStep { registry_value: 19, notch_11: None,     lol_slider: 95,  multiplier: 3.25    },
    WpsStep { registry_value: 20, notch_11: Some(11), lol_slider: 100, multiplier: 3.5     },
];

pub fn wps_table() -> &'static [WpsStep] {
    &WPS_TABLE
}

pub fn lol_slider_table() -> Vec<LolSliderStep> {
    WPS_TABLE
        .iter()
        .map(|s| LolSliderStep {
            slider: s.lol_slider,
            registry_value: s.registry_value,
            multiplier: s.multiplier,
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WpsRecommendation {
    pub step: WpsStep,
    pub resulting_2d_dpi: f64,
    /// Relative signed error in percent: `(resulting - target) / target * 100`.
    pub error_pct: f64,
}

/// Finds the nearest Windows / LoL slider step for a given hardware DPI and target 2D eDPI.
pub fn nearest_wps_step(hardware_dpi: f64, target_2d_dpi: f64) -> WpsRecommendation {
    let mut best = WPS_TABLE[9]; // default 6/11 (1.0)
    let mut best_abs_err = f64::INFINITY;

    for step in WPS_TABLE {
        let achieved = hardware_dpi * step.multiplier;
        let abs_err = (achieved - target_2d_dpi).abs();
        if abs_err < best_abs_err {
            best_abs_err = abs_err;
            best = step;
        }
    }

    let resulting_2d_dpi = hardware_dpi * best.multiplier;
    let error_pct = if target_2d_dpi.abs() > 1e-9 {
        (resulting_2d_dpi - target_2d_dpi) / target_2d_dpi * 100.0
    } else {
        0.0
    };

    WpsRecommendation {
        step: best,
        resulting_2d_dpi,
        error_pct,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HardwareDpiRecommendation {
    pub recommended_dpi: u32,
    pub error_pct: f64,
    pub recalculated_cs2_sens: f64,
}

/// Recommends the nearest hardware mouse DPI (e.g. step 50) when not using RawAccel,
/// together with the recalculated CS2 sensitivity that preserves the original 3D eDPI.
pub fn nearest_hardware_dpi(
    target_2d_dpi: f64,
    dpi_step: u32,
    orig_dpi: f64,
    orig_cs2_sens: f64,
) -> HardwareDpiRecommendation {
    let step = dpi_step.max(1) as f64;
    let recommended = ((target_2d_dpi / step).round() * step).max(step) as u32;
    let error_pct = if target_2d_dpi.abs() > 1e-9 {
        (recommended as f64 - target_2d_dpi) / target_2d_dpi * 100.0
    } else {
        0.0
    };
    let edpi_3d = orig_dpi * orig_cs2_sens;
    let recalculated_cs2_sens = edpi_3d / recommended as f64;

    HardwareDpiRecommendation {
        recommended_dpi: recommended,
        error_pct,
        recalculated_cs2_sens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_wps_for_800_to_287() {
        let rec = nearest_wps_step(800.0, 287.52);
        assert_eq!(rec.step.registry_value, 5);
        assert_eq!(rec.step.lol_slider, 25);
        assert!((rec.resulting_2d_dpi - 300.0).abs() < 1e-6);
        assert!(rec.error_pct > 0.0 && rec.error_pct < 5.0);
    }

    #[test]
    fn nearest_hardware_dpi_rounds_to_50() {
        let rec = nearest_hardware_dpi(287.52, 50, 800.0, 1.3);
        assert_eq!(rec.recommended_dpi, 300);
        assert!((rec.recalculated_cs2_sens - (1040.0 / 300.0)).abs() < 1e-9);
    }
}
