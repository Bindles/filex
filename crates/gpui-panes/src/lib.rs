//! Resizable side panels for GPUI.
//!
//! The model is plain Rust: a width between a minimum and a maximum, a drag
//! step, and a short eased move that lasts [`MOTION_MS`]. The width can be
//! saved to a small text file and loaded again, so it survives a restart.
//! The drawing is one thin divider; the app owns the panel beside it.

/// The length of a panel move, in milliseconds. Motion shows where a thing
/// came from. It is never decoration.
pub const MOTION_MS: u64 = 120;

use gpui::{Div, Styled, div, px, rgb};

/// Smoothstep on 0..=1: slow at both ends, quick in the middle.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Debug, Clone, Copy)]
struct Move {
    from: f32,
    to: f32,
    start_ms: u64,
}

/// One side panel: its width, its limits and an optional 120 ms move.
#[derive(Debug, Clone)]
pub struct Pane {
    width: f32,
    min: f32,
    max: f32,
    motion: Option<Move>,
}

impl Pane {
    pub fn new(width: f32, min: f32, max: f32) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        Self {
            width: width.clamp(min, max),
            min,
            max,
            motion: None,
        }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn min(&self) -> f32 {
        self.min
    }

    pub fn max(&self) -> f32 {
        self.max
    }

    /// Sets the width at once. A move in progress stops where it is.
    pub fn set_width(&mut self, width: f32) -> f32 {
        self.width = width.clamp(self.min, self.max);
        self.motion = None;
        self.width
    }

    /// Moves the panel by a drag step. Returns the new width.
    pub fn drag_by(&mut self, delta: f32) -> f32 {
        self.set_width(self.width + delta)
    }

    /// Starts a move to `target` that lasts [`MOTION_MS`] from `now_ms`.
    /// The target is clamped to the panel's limits.
    pub fn animate_to(&mut self, target: f32, now_ms: u64) {
        let target = target.clamp(self.min, self.max);
        if (target - self.width).abs() < 0.01 {
            self.width = target;
            self.motion = None;
            return;
        }
        self.motion = Some(Move {
            from: self.width,
            to: target,
            start_ms: now_ms,
        });
    }

    /// The width at `now_ms`, advanced along the current move if there is
    /// one. The move lands exactly on its target and then is gone.
    pub fn tick(&mut self, now_ms: u64) -> f32 {
        let Some(motion) = self.motion else {
            return self.width;
        };
        let elapsed = now_ms.saturating_sub(motion.start_ms);
        if elapsed >= MOTION_MS {
            self.width = motion.to;
            self.motion = None;
        } else {
            let t = elapsed as f32 / MOTION_MS as f32;
            self.width = (motion.from + (motion.to - motion.from) * ease(t))
                .clamp(self.min, self.max);
        }
        self.width
    }

    /// True while a move is still on its way at `now_ms`.
    pub fn is_animating(&self, now_ms: u64) -> bool {
        self.motion
            .map(|motion| now_ms.saturating_sub(motion.start_ms) < MOTION_MS)
            .unwrap_or(false)
    }

    /// Reads a width from `path`. A missing or unreadable file gives `default`.
    pub fn load(path: &std::path::Path, default: f32, min: f32, max: f32) -> Self {
        let width = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| text.trim().parse::<f32>().ok())
            .filter(|width| width.is_finite())
            .unwrap_or(default);
        Self::new(width, min, max)
    }

    /// Writes the width to `path` as one decimal number.
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, format!("{:.1}\n", self.width))
    }
}

/// A thin vertical handle for the edge of a panel. The app adds the mouse
/// handlers and an id; when `active` is true the handle shows the accent.
pub fn divider(active: bool) -> Div {
    let color = if active { rgb(0xffb27a) } else { rgb(0x26262b) };
    div()
        .w(px(6.0))
        .h_full()
        .flex_none()
        .bg(color)
        .cursor_col_resize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_clamps_and_bad_limits_swap() {
        let pane = Pane::new(500.0, 180.0, 320.0);
        assert_eq!(pane.width(), 320.0);
        let mut backwards = Pane::new(100.0, 300.0, 180.0);
        assert_eq!(backwards.min(), 180.0);
        assert_eq!(backwards.max(), 300.0);
        assert_eq!(backwards.set_width(100.0), 180.0);
    }

    #[test]
    fn a_drag_step_stops_at_the_limits() {
        let mut pane = Pane::new(240.0, 180.0, 320.0);
        assert_eq!(pane.drag_by(40.0), 280.0);
        assert_eq!(pane.drag_by(200.0), 320.0);
        assert_eq!(pane.drag_by(-500.0), 180.0);
    }

    #[test]
    fn a_move_lands_exactly_on_its_target_at_120_ms() {
        let mut pane = Pane::new(240.0, 180.0, 320.0);
        pane.animate_to(320.0, 1_000);
        assert!(pane.is_animating(1_000));
        assert_eq!(pane.tick(1_000), 240.0);

        // Halfway through, the smoothstep puts the width at the middle.
        let half = pane.tick(1_060);
        assert!((half - 280.0).abs() < 0.01, "half was {half}");
        assert!(pane.is_animating(1_060));

        assert_eq!(pane.tick(1_119), pane.width());
        assert!(pane.is_animating(1_119));
        assert_eq!(pane.tick(1_120), 320.0);
        assert!(!pane.is_animating(1_120));
        assert_eq!(pane.tick(1_500), 320.0);
    }

    #[test]
    fn a_move_target_is_clamped_and_a_set_stops_the_move() {
        let mut pane = Pane::new(240.0, 180.0, 320.0);
        pane.animate_to(999.0, 0);
        assert_eq!(pane.tick(120), 320.0);

        pane.animate_to(180.0, 0);
        assert!(pane.is_animating(10));
        pane.set_width(260.0);
        assert!(!pane.is_animating(10));
        assert_eq!(pane.tick(500), 260.0);
    }

    #[test]
    fn ease_has_its_ends_and_its_middle() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!((ease(0.5) - 0.5).abs() < 0.0001);
        assert_eq!(ease(-2.0), 0.0);
        assert_eq!(ease(3.0), 1.0);
    }

    #[test]
    fn a_width_survives_a_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("panes").join("sidebar.txt");
        let pane = Pane::new(251.5, 180.0, 320.0);
        pane.save(&path).unwrap();

        let loaded = Pane::load(&path, 220.0, 180.0, 320.0);
        assert_eq!(loaded.width(), 251.5);

        // A missing file and a broken file both fall back to the default.
        let missing = Pane::load(&dir.path().join("none.txt"), 220.0, 180.0, 320.0);
        assert_eq!(missing.width(), 220.0);
        std::fs::write(&path, "not a number").unwrap();
        let broken = Pane::load(&path, 220.0, 180.0, 320.0);
        assert_eq!(broken.width(), 220.0);

        // A saved width outside the limits is clamped on load.
        std::fs::write(&path, "900").unwrap();
        let wide = Pane::load(&path, 220.0, 180.0, 320.0);
        assert_eq!(wide.width(), 320.0);
    }
}
