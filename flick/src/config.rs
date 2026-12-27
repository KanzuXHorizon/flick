use crate::metrics::{
    Anchor, InlinePreset, InlineSeparator, LayoutPreset, MetricId, ResourceProfile,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FlickConfig {
    pub schema_version: u32,
    pub profile: ResourceProfile,
    pub layout: LayoutPreset,
    pub inline_preset: InlinePreset,
    pub inline_separator: InlineSeparator,
    pub inline_lime_accent: bool,
    pub inline_outline: bool,
    pub inline_bg_opacity_pct: u8,
    pub inline_anchor_right: bool,
    pub anchor: Anchor,
    pub margin_x_dip: i32,
    pub margin_y_dip: i32,
    pub visible_metrics: Vec<MetricId>,
    pub pos_x: i32,
    pub pos_y: i32,
    pub opacity_pct: u8,
    pub scale_pct: u16,
    pub update_hz: u8,
    pub start_hidden: bool,
    pub start_minimized: bool,
    pub auto_show_in_games: bool,
    pub show_game_toast: bool,
    pub avoid_dgpu_on_battery: bool,
}

impl Default for FlickConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            profile: ResourceProfile::Balanced,
            layout: LayoutPreset::Inline,
            inline_preset: InlinePreset::Signature,
            inline_separator: InlineSeparator::Pipe,
            inline_lime_accent: false,
            inline_outline: false,
            inline_bg_opacity_pct: 78,
            inline_anchor_right: true,
            anchor: Anchor::TopRight,
            margin_x_dip: 8,
            margin_y_dip: 8,
            visible_metrics: vec![
                MetricId::Fps,
                MetricId::Fps1pLow,
                MetricId::Frametime,
                MetricId::Gpu,
                MetricId::GpuTemp,
                MetricId::Cpu,
                MetricId::Ram,
            ],
            pos_x: 24,
            pos_y: 8,
            opacity_pct: 94,
            scale_pct: 100,
            update_hz: 2,
            start_hidden: false,
            start_minimized: true,
            auto_show_in_games: false,
            show_game_toast: true,
            avoid_dgpu_on_battery: true,
        }
    }
}

impl FlickConfig {
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("flick").join("config.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        Self::load_from(&path)
    }

    pub fn load_from(path: &std::path::Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match toml::from_str::<Self>(&raw) {
            Ok(mut cfg) => {
                cfg.sanitize();
                cfg
            }
            Err(_) => {
                // Back up corrupted config so users never silently lose data.
                let backup = path.with_extension("toml.corrupt");
                let _ = std::fs::copy(path, backup);
                Self::default()
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, body)?;
        // Windows std::fs::rename replaces existing target cleanly on NTFS; fallback remove+rename if needed.
        match std::fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(_) => {
                let _ = std::fs::remove_file(path);
                std::fs::rename(&tmp, path)
            }
        }
    }

    pub fn sanitize(&mut self) {
        self.opacity_pct = self.opacity_pct.clamp(0, 100);
        self.inline_bg_opacity_pct = self.inline_bg_opacity_pct.min(100);
        self.margin_x_dip = self.margin_x_dip.clamp(0, 200);
        self.margin_y_dip = self.margin_y_dip.clamp(0, 200);
        self.scale_pct = self.scale_pct.clamp(80, 160);
        self.update_hz = self.update_hz.clamp(1, 10);
        if self.visible_metrics.is_empty() {
            self.visible_metrics = vec![MetricId::Cpu, MetricId::Ram];
        }
    }

    pub fn apply_inline_preset(&mut self, preset: InlinePreset) {
        self.inline_preset = preset;
        self.visible_metrics = match preset {
            InlinePreset::Essential => vec![
                MetricId::Fps,
                MetricId::Fps1pLow,
                MetricId::Gpu,
                MetricId::GpuTemp,
                MetricId::Cpu,
                MetricId::Ram,
            ],
            InlinePreset::Signature => vec![
                MetricId::Fps,
                MetricId::Fps1pLow,
                MetricId::Frametime,
                MetricId::Gpu,
                MetricId::GpuTemp,
                MetricId::Cpu,
                MetricId::Ram,
            ],
            InlinePreset::Full => vec![
                MetricId::Fps,
                MetricId::Fps1pLow,
                MetricId::Frametime,
                MetricId::Gpu,
                MetricId::GpuTemp,
                MetricId::GpuClock,
                MetricId::GpuPower,
                MetricId::Cpu,
                MetricId::Ram,
                MetricId::Vram,
            ],
        };
    }

    pub fn effective_metrics(&self) -> Vec<MetricId> {
        match self.layout {
            LayoutPreset::Minimal => vec![MetricId::Fps, MetricId::Frametime],
            LayoutPreset::Inline
            | LayoutPreset::Compact
            | LayoutPreset::Vertical
            | LayoutPreset::Custom => self.visible_metrics.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_and_sanitize() {
        let mut cfg = FlickConfig::default();
        cfg.opacity_pct = 5;
        cfg.update_hz = 99;
        cfg.sanitize();
        assert_eq!(cfg.opacity_pct, 5);
        assert_eq!(cfg.update_hz, 10);

        let raw = toml::to_string(&cfg).unwrap();
        let decoded: FlickConfig = toml::from_str(&raw).unwrap();
        assert_eq!(decoded.profile, ResourceProfile::Balanced);
        assert_eq!(decoded.layout, LayoutPreset::Inline);
        assert_eq!(decoded.inline_preset, InlinePreset::Signature);
    }

    #[test]
    fn inline_config_effective_metrics_match_presets() {
        let mut cfg = FlickConfig::default();
        cfg.layout = LayoutPreset::Inline;
        cfg.apply_inline_preset(InlinePreset::Essential);
        assert_eq!(cfg.effective_metrics().len(), 6);
        cfg.apply_inline_preset(InlinePreset::Full);
        assert_eq!(cfg.effective_metrics().len(), 10);
        assert!(cfg.effective_metrics().contains(&MetricId::Vram));
        cfg.visible_metrics.retain(|&m| m != MetricId::Vram);
        assert!(!cfg.effective_metrics().contains(&MetricId::Vram));
        cfg.apply_inline_preset(InlinePreset::Signature);
        assert_eq!(cfg.effective_metrics().len(), 7);
    }

    #[test]
    fn corrupt_config_backs_up_and_recovers_defaults() {
        let dir = std::env::temp_dir().join(format!("flick_cfg_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "not valid = [toml").unwrap();

        let cfg = FlickConfig::load_from(&path);
        assert_eq!(cfg.profile, ResourceProfile::Balanced);
        assert!(dir.join("config.toml.corrupt").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_save_overwrites_existing_file() {
        let dir = std::env::temp_dir().join(format!("flick_atomic_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");

        let mut cfg = FlickConfig::default();
        cfg.update_hz = 2;
        cfg.save_to(&path).unwrap();
        cfg.update_hz = 4;
        cfg.save_to(&path).unwrap();

        let loaded = FlickConfig::load_from(&path);
        assert_eq!(loaded.update_hz, 4);
        assert!(!dir.join("config.toml.tmp").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
