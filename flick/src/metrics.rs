use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceProfile {
    Lite,
    Balanced,
    Advanced,
}

#[allow(dead_code)]
impl ResourceProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lite => "Lite",
            Self::Balanced => "Balanced",
            Self::Advanced => "Advanced",
        }
    }

    pub fn from_arg(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "lite" => Some(Self::Lite),
            "balanced" => Some(Self::Balanced),
            "advanced" => Some(Self::Advanced),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    MidLeft,
    Center,
    MidRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor {
    pub const ALL: [Anchor; 9] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::MidLeft,
        Self::Center,
        Self::MidRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::TopLeft => "↖",
            Self::TopCenter => "↑",
            Self::TopRight => "↗",
            Self::MidLeft => "←",
            Self::Center => "·",
            Self::MidRight => "→",
            Self::BottomLeft => "↙",
            Self::BottomCenter => "↓",
            Self::BottomRight => "↘",
        }
    }

    /// Computes `(x, y)` inside `mon_rect` so right anchors grow left and bottom anchors grow up.
    pub fn place(
        self,
        mon_left: i32,
        mon_top: i32,
        mon_right: i32,
        mon_bottom: i32,
        hud_w: i32,
        hud_h: i32,
        mx: i32,
        my: i32,
    ) -> (i32, i32) {
        let x = match self {
            Self::TopLeft | Self::MidLeft | Self::BottomLeft => mon_left + mx,
            Self::TopCenter | Self::Center | Self::BottomCenter => {
                mon_left + ((mon_right - mon_left) - hud_w) / 2 + mx
            }
            Self::TopRight | Self::MidRight | Self::BottomRight => mon_right - mx - hud_w,
        };
        let y = match self {
            Self::TopLeft | Self::TopCenter | Self::TopRight => mon_top + my,
            Self::MidLeft | Self::Center | Self::MidRight => {
                mon_top + ((mon_bottom - mon_top) - hud_h) / 2 + my
            }
            Self::BottomLeft | Self::BottomCenter | Self::BottomRight => mon_bottom - my - hud_h,
        };
        let cx = x.clamp(mon_left, (mon_right - hud_w).max(mon_left));
        let cy = y.clamp(mon_top, (mon_bottom - hud_h).max(mon_top));
        (cx, cy)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutPreset {
    Inline,
    Minimal,
    Compact,
    Vertical,
    Custom,
}

impl LayoutPreset {
    pub fn next(self) -> Self {
        match self {
            Self::Inline => Self::Minimal,
            Self::Minimal => Self::Compact,
            Self::Compact => Self::Vertical,
            Self::Vertical | Self::Custom => Self::Inline,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inline => "Inline",
            Self::Minimal => "Minimal",
            Self::Compact => "Compact",
            Self::Vertical => "Vertical",
            Self::Custom => "Custom",
        }
    }

    pub fn default_margin_dip(self) -> i32 {
        match self {
            Self::Inline => 8,
            Self::Minimal | Self::Compact => 12,
            Self::Vertical | Self::Custom => 16,
        }
    }

    pub fn from_arg(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "inline" => Some(Self::Inline),
            "minimal" => Some(Self::Minimal),
            "compact" => Some(Self::Compact),
            "vertical" => Some(Self::Vertical),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlinePreset {
    Essential,
    Full,
    Signature,
}

impl InlinePreset {
    pub fn from_arg(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "essential" => Some(Self::Essential),
            "full" => Some(Self::Full),
            "signature" => Some(Self::Signature),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlineSeparator {
    Pipe,
    Dot,
    Space,
}

#[allow(dead_code)]
impl InlineSeparator {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pipe => "  |  ",
            Self::Dot => "  ·  ",
            Self::Space => "    ",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Pipe => Self::Dot,
            Self::Dot => Self::Space,
            Self::Space => Self::Pipe,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricId {
    Fps,
    Fps1pLow,
    Frametime,
    Cpu,
    Gpu,
    GpuTemp,
    Ram,
    Vram,
    GpuPower,
    GpuClock,
}

impl MetricId {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fps => "FPS",
            Self::Fps1pLow => "1% Low",
            Self::Frametime => "Frame",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::GpuTemp => "Temp",
            Self::Ram => "RAM",
            Self::Vram => "VRAM",
            Self::GpuPower => "Power",
            Self::GpuClock => "Clock",
        }
    }

    pub const ALL: [MetricId; 10] = [
        Self::Fps,
        Self::Fps1pLow,
        Self::Frametime,
        Self::Cpu,
        Self::Gpu,
        Self::GpuTemp,
        Self::Ram,
        Self::Vram,
        Self::GpuPower,
        Self::GpuClock,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freshness {
    Unavailable,
    Fresh,
    Stale,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameStats {
    pub fps_avg: f32,
    /// True 1% Low: 1000 / mean(worst 1% of frametimes). `None` during warm-up (< 60 frames).
    pub fps_1p_low: Option<f32>,
    /// Separate P99 frametime (ms) at the 99th percentile.
    pub p99_frametime_ms: Option<f32>,
    /// Window average frametime (ms) so `fps_avg * avg_frametime_ms ≈ 1000.0`.
    pub avg_frametime_ms: f32,
    pub last_frametime_ms: f32,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct HudSnapshot {
    pub freshness: Freshness,
    pub updated_at: Option<Instant>,
    pub fps_avg: Option<f32>,
    pub fps_1p_low: Option<f32>,
    pub frametime_ms: Option<f32>,
    pub p99_frametime_ms: Option<f32>,
    pub gpu_latency_ms: Option<f32>,
    pub render_latency_ms: Option<f32>,
    pub display_latency_ms: Option<f32>,
    pub cpu_busy_ms: Option<f32>,
    pub gpu_busy_ms: Option<f32>,
    pub target_pid: Option<u32>,
    pub cpu_pct: Option<f32>,
    pub ram_used_gb: Option<f32>,
    pub ram_total_gb: Option<f32>,
    pub gpu_pct: Option<f32>,
    pub gpu_temp_c: Option<u32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_clock_mhz: Option<u32>,
    pub vram_used_gb: Option<f32>,
    pub vram_total_gb: Option<f32>,
}

impl Default for HudSnapshot {
    fn default() -> Self {
        Self {
            freshness: Freshness::Unavailable,
            updated_at: None,
            fps_avg: None,
            fps_1p_low: None,
            frametime_ms: None,
            p99_frametime_ms: None,
            gpu_latency_ms: None,
            render_latency_ms: None,
            display_latency_ms: None,
            cpu_busy_ms: None,
            gpu_busy_ms: None,
            target_pid: None,
            cpu_pct: None,
            ram_used_gb: None,
            ram_total_gb: None,
            gpu_pct: None,
            gpu_temp_c: None,
            gpu_power_w: None,
            gpu_clock_mhz: None,
            vram_used_gb: None,
            vram_total_gb: None,
        }
    }
}

impl HudSnapshot {
    /// Formats a single metric cell cleanly.
    /// Unavailable telemetry renders `--` with no dangling units (`°C`/`ms`/`%`).
    pub fn format_metric(&self, id: MetricId) -> String {
        match id {
            MetricId::Fps => match self.fps_avg {
                Some(v) => format!("{:.0}", v.clamp(0.0, 9999.0)),
                None => "--".to_string(),
            },
            MetricId::Fps1pLow => match self.fps_1p_low {
                Some(v) => format!("{:.0}", v.clamp(0.0, 9999.0)),
                None => "--".to_string(),
            },
            MetricId::Frametime => match self.frametime_ms {
                Some(v) => format!("{:.2} ms", v.clamp(0.0, 999.9)),
                None => "--".to_string(),
            },
            MetricId::Cpu => match self.cpu_pct {
                Some(v) => format!("{:.0}%", v.clamp(0.0, 100.0)),
                None => "--".to_string(),
            },
            MetricId::Gpu => match self.gpu_pct {
                Some(v) => format!("{:.0}%", v.clamp(0.0, 100.0)),
                None => "--".to_string(),
            },
            MetricId::GpuTemp => match self.gpu_temp_c {
                Some(v) => format!("{}°C", v),
                None => "--".to_string(),
            },
            MetricId::Ram => match self.ram_used_gb {
                Some(v) => format!("{:.1} GB", v),
                None => "--".to_string(),
            },
            MetricId::Vram => match self.vram_used_gb {
                Some(v) => format!("{:.1} GB", v),
                None => "--".to_string(),
            },
            MetricId::GpuPower => match self.gpu_power_w {
                Some(v) => format!("{:.0} W", v),
                None => "--".to_string(),
            },
            MetricId::GpuClock => match self.gpu_clock_mhz {
                Some(v) => format!("{} MHz", v),
                None => "--".to_string(),
            },
        }
    }

    pub fn metric_is_available(&self, id: MetricId) -> bool {
        match id {
            MetricId::Fps => self.fps_avg.is_some(),
            MetricId::Fps1pLow => self.fps_1p_low.is_some(),
            MetricId::Frametime => self.frametime_ms.is_some(),
            MetricId::Cpu => self.cpu_pct.is_some(),
            MetricId::Gpu => self.gpu_pct.is_some(),
            MetricId::GpuTemp => self.gpu_temp_c.is_some(),
            MetricId::Ram => self.ram_used_gb.is_some(),
            MetricId::Vram => self.vram_used_gb.is_some(),
            MetricId::GpuPower => self.gpu_power_w.is_some(),
            MetricId::GpuClock => self.gpu_clock_mhz.is_some(),
        }
    }

    pub fn metric_alert_color(&self, id: MetricId) -> u32 {
        // FLICK P3.5 Design System: Graphite #121417 + Lime #C7EF99.
        const NEUTRAL: u32 = 0xEDF1F5;
        const UNAVAIL: u32 = 0x64707D;
        const AMBER: u32 = 0xF59E0B;
        const RED: u32 = 0xEF4444;
        const LIME: u32 = 0xC7EF99;

        if !self.metric_is_available(id) {
            return UNAVAIL;
        }
        match id {
            MetricId::Fps => match self.fps_avg {
                Some(v) if v < 30.0 => RED,
                Some(v) if v < 60.0 => AMBER,
                Some(_) => LIME,
                None => UNAVAIL,
            },
            MetricId::GpuTemp => match self.gpu_temp_c {
                Some(v) if v >= 87 => RED,
                Some(v) if v >= 80 => AMBER,
                _ => NEUTRAL,
            },
            MetricId::Cpu => match self.cpu_pct {
                Some(v) if v >= 92.0 => AMBER,
                _ => NEUTRAL,
            },
            _ => NEUTRAL,
        }
    }
}

/// Fixed-capacity rolling frame-time buffer (30s window default, zero per-frame allocation).
pub struct FrameHistory {
    samples_ms: Vec<f32>,
    write_idx: usize,
    len: usize,
    window_ms: f32,
}

impl FrameHistory {
    pub fn new(capacity: usize, window_ms: f32) -> Self {
        Self {
            samples_ms: vec![0.0; capacity.max(64)],
            write_idx: 0,
            len: 0,
            window_ms: window_ms.max(1000.0),
        }
    }

    pub fn push(&mut self, frametime_ms: f32) {
        if !frametime_ms.is_finite() || frametime_ms <= 0.0 {
            return;
        }
        self.samples_ms[self.write_idx] = frametime_ms;
        self.write_idx = (self.write_idx + 1) % self.samples_ms.len();
        if self.len < self.samples_ms.len() {
            self.len += 1;
        }
    }

    pub fn clear(&mut self) {
        self.write_idx = 0;
        self.len = 0;
    }

    /// Computes `FrameStats` over up to `window_ms` of recent frames.
    /// - `fps_avg` = frame_count * 1000 / total_ms
    /// - `fps_1p_low` = 1000 / mean(worst 1% frametimes)
    /// - `p99_frametime_ms` = 99th percentile frametime in ms
    pub fn stats(&self, scratch: &mut Vec<f32>) -> Option<FrameStats> {
        if self.len == 0 {
            return None;
        }
        scratch.clear();
        let cap = self.samples_ms.len();
        let mut total_ms = 0.0f32;
        let mut last_ms = 0.0f32;

        for offset in 0..self.len {
            let idx = (self.write_idx + cap - 1 - offset) % cap;
            let ft = self.samples_ms[idx];
            if offset == 0 {
                last_ms = ft;
            }
            if total_ms + ft > self.window_ms && !scratch.is_empty() {
                break;
            }
            total_ms += ft;
            scratch.push(ft);
        }

        if total_ms <= 0.0 || scratch.is_empty() {
            return None;
        }
        let count = scratch.len();
        let fps_avg = (count as f32 * 1000.0) / total_ms;
        let avg_frametime_ms = total_ms / count as f32;

        // Require >= 60 displayed frames before reporting 1% Low / P99 so startup or
        // sparse desktop redraws never emit misleading values like `1% Low: 3`.
        let (fps_1p_low, p99_frametime_ms) = if count >= 60 {
            scratch.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let p99_idx = ((count as f32) * 0.99).floor() as usize;
            let p99_ms = scratch[p99_idx.min(count - 1)];

            let tail_count = ((count as f32) * 0.01).ceil() as usize;
            let tail_count = tail_count.max(1).min(count);
            let tail_start = count - tail_count;
            let tail_mean_ms = scratch[tail_start..].iter().sum::<f32>() / tail_count as f32;
            let low1 = if tail_mean_ms > 0.0 {
                Some(1000.0 / tail_mean_ms)
            } else {
                None
            };
            (low1, Some(p99_ms))
        } else {
            (None, None)
        };

        Some(FrameStats {
            fps_avg,
            fps_1p_low,
            p99_frametime_ms,
            avg_frametime_ms,
            last_frametime_ms: last_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_places_right_and_bottom_inward() {
        let (x, y) = Anchor::TopRight.place(0, 0, 1920, 1080, 300, 40, 12, 12);
        assert_eq!((x, y), (1608, 12));
        // Growing wider shifts left edge inward, keeping right edge fixed at 1908.
        let (x2, _) = Anchor::TopRight.place(0, 0, 1920, 1080, 420, 40, 12, 12);
        assert_eq!(x2 + 420, 1908);
        // Negative monitor coordinates (secondary left monitor) stay clamped inside it.
        let (xm, ym) = Anchor::TopRight.place(-1920, 0, 0, 1080, 200, 40, 8, 8);
        assert_eq!((xm, ym), (-208, 8));
    }

    #[test]
    fn inline_preset_and_separator_parse() {
        assert_eq!(LayoutPreset::from_arg("inline"), Some(LayoutPreset::Inline));
        assert_eq!(LayoutPreset::Inline.next(), LayoutPreset::Minimal);
        assert_eq!(
            InlinePreset::from_arg("signature"),
            Some(InlinePreset::Signature)
        );
        assert_eq!(InlineSeparator::Pipe.next(), InlineSeparator::Dot);
        assert_eq!(InlineSeparator::Dot.next(), InlineSeparator::Space);
        assert_eq!(InlineSeparator::Space.next(), InlineSeparator::Pipe);
    }

    #[test]
    fn unavailable_metrics_never_fabricate_numbers() {
        let s = HudSnapshot::default();
        assert_eq!(s.format_metric(MetricId::Fps), "--");
        assert_eq!(s.format_metric(MetricId::GpuTemp), "--");
        assert_eq!(s.format_metric(MetricId::Frametime), "--");
        assert_eq!(s.metric_alert_color(MetricId::Fps), 0x64707D);
    }

    #[test]
    fn frame_history_computes_avg_and_1p_low_with_spike() {
        let mut h = FrameHistory::new(4096, 30_000.0);
        for _ in 0..198 {
            h.push(10.0); // 100 FPS steady
        }
        h.push(25.0);
        h.push(40.0); // 25 FPS spike in worst 1%

        let mut scratch = Vec::with_capacity(256);
        let st = h.stats(&mut scratch).unwrap();
        assert!((st.last_frametime_ms - 40.0).abs() < 0.01);
        assert!(
            st.fps_avg > 95.0 && st.fps_avg < 100.0,
            "avg={}",
            st.fps_avg
        );
        // Worst 1% of 200 frames = [25.0, 40.0], mean = 32.5 ms -> 1% Low = 30.77 FPS.
        assert!(
            (st.fps_1p_low.unwrap() - (1000.0 / 32.5)).abs() < 0.2,
            "low1={:?}",
            st.fps_1p_low
        );
        assert!(
            (st.p99_frametime_ms.unwrap() - 25.0).abs() < 0.01,
            "p99={:?}",
            st.p99_frametime_ms
        );
        assert!((st.fps_avg * st.avg_frametime_ms - 1000.0).abs() < 0.1);
    }

    #[test]
    fn frame_history_stable_60_and_120_fps() {
        let mut h60 = FrameHistory::new(4096, 30_000.0);
        for _ in 0..120 {
            h60.push(1000.0 / 60.0);
        }
        let mut sc = Vec::new();
        let s60 = h60.stats(&mut sc).unwrap();
        assert!((s60.fps_avg - 60.0).abs() < 0.1);
        assert!((s60.fps_1p_low.unwrap() - 60.0).abs() < 0.1);
        assert!((s60.avg_frametime_ms - 16.666).abs() < 0.05);

        let mut h120 = FrameHistory::new(4096, 30_000.0);
        for _ in 0..180 {
            h120.push(1000.0 / 120.0);
        }
        let s120 = h120.stats(&mut sc).unwrap();
        assert!((s120.fps_avg - 120.0).abs() < 0.1);
        assert!((s120.fps_1p_low.unwrap() - 120.0).abs() < 0.1);
        assert!((s120.avg_frametime_ms - 8.333).abs() < 0.05);
    }

    #[test]
    fn frame_history_suppresses_1p_low_when_insufficient_samples() {
        let mut h = FrameHistory::new(4096, 30_000.0);
        for _ in 0..15 {
            h.push(10.0);
        }
        h.push(333.0);
        let mut sc = Vec::new();
        let st = h.stats(&mut sc).unwrap();
        assert!(st.fps_1p_low.is_none());
        assert!(st.p99_frametime_ms.is_none());
    }

    #[test]
    fn frame_history_variable_pacing_math() {
        let mut h = FrameHistory::new(4096, 30_000.0);
        for _ in 0..60 {
            h.push(10.0);
            h.push(20.0);
        }
        let mut sc = Vec::new();
        let st = h.stats(&mut sc).unwrap();
        assert!((st.avg_frametime_ms - 15.0).abs() < 0.05);
        assert!((st.fps_avg - (1000.0 / 15.0)).abs() < 0.1);
    }

    #[test]
    fn frame_history_resets_cleanly_on_pid_or_swapchain_change() {
        let mut h = FrameHistory::new(4096, 30_000.0);
        for _ in 0..100 {
            h.push(10.0);
        }
        h.clear();
        let mut sc = Vec::new();
        assert!(h.stats(&mut sc).is_none());
    }

    #[test]
    fn gpu_100_percent_stays_neutral_color() {
        let s = HudSnapshot {
            gpu_pct: Some(100.0),
            ..Default::default()
        };
        assert_eq!(s.metric_alert_color(MetricId::Gpu), 0xEDF1F5);
    }
}
