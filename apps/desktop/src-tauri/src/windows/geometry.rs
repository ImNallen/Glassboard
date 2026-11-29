use serde::{Deserialize, Serialize};
use tauri::{
    LogicalPosition, LogicalSize, PhysicalPosition, PhysicalRect, PhysicalSize, Position, Size,
};

/// Logical window sizes. The toolbar's includes 12 logical pixels around it for its shadow.
pub(crate) const TOOLBAR_SIZE: (f64, f64) = (780.0, 76.0);
pub(crate) const SETTINGS_SIZE: (f64, f64) = (380.0, 620.0);
pub(crate) const TUTORIAL_SIZE: (f64, f64) = (400.0, 330.0);

/// The scale tao bakes into a "physical" coordinate. On macOS tao multiplies points by a
/// display's scale: a monitor's own for its rectangle, the primary display's for the cursor,
/// and a window's current one when placing it, which is the display it is leaving. Points are
/// the one space every macOS display shares. Windows and Linux coordinates are pixels throughout.
pub(crate) fn coordinate_scale(scale_factor: f64) -> f64 {
    if cfg!(target_os = "macos") {
        scale_factor
    } else {
        1.0
    }
}
/// Multiplies a tao cursor position into the pixels of a display with `scale`.
pub(crate) fn cursor_factor(scale: f64, primary_scale: f64) -> f64 {
    coordinate_scale(scale) / coordinate_scale(primary_scale)
}
/// The index of the display under a tao cursor position, each given as its pixel
/// rectangle and scale.
pub(crate) fn monitor_under_cursor(
    cursor: (f64, f64),
    primary_scale: f64,
    monitors: impl IntoIterator<Item = (Rect, f64)>,
) -> Option<usize> {
    monitors.into_iter().position(|(rect, scale)| {
        let factor = cursor_factor(scale, primary_scale);
        rect.contains(cursor.0 * factor, cursor.1 * factor, 0.0)
    })
}

/// A rectangle in the pixels of one display, unless a method says otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl From<PhysicalRect<i32, u32>> for Rect {
    fn from(PhysicalRect { position, size }: PhysicalRect<i32, u32>) -> Self {
        Self {
            x: position.x.into(),
            y: position.y.into(),
            width: size.width.into(),
            height: size.height.into(),
        }
    }
}

impl Rect {
    pub(crate) fn work_area(monitor: &tauri::Monitor) -> Self {
        (*monitor.work_area()).into()
    }
    pub(crate) fn monitor(monitor: &tauri::Monitor) -> Self {
        PhysicalRect {
            position: *monitor.position(),
            size: *monitor.size(),
        }
        .into()
    }
    fn map(self, f: fn(f64) -> f64) -> Self {
        Self {
            x: f(self.x),
            y: f(self.y),
            width: f(self.width),
            height: f(self.height),
        }
    }
    /// Whether a point is inside this rectangle or within `margin` of it.
    pub(crate) fn contains(&self, x: f64, y: f64, margin: f64) -> bool {
        x >= self.x - margin
            && y >= self.y - margin
            && x < self.x + self.width + margin
            && y < self.y + self.height + margin
    }
    /// How far a point is from this rectangle, zero inside it.
    pub(crate) fn distance(&self, x: f64, y: f64) -> f64 {
        let dx = (self.x - x).max(x - (self.x + self.width)).max(0.0);
        let dy = (self.y - y).max(y - (self.y + self.height)).max(0.0);
        dx.hypot(dy)
    }
    /// This rectangle in CSS pixels of a webview whose top-left is at `origin`.
    pub(crate) fn in_css(self, origin: PhysicalPosition<i32>, scale: f64) -> Self {
        Self {
            x: (self.x - f64::from(origin.x)) / scale,
            y: (self.y - f64::from(origin.y)) / scale,
            width: self.width / scale,
            height: self.height / scale,
        }
    }
    /// A logical `size` in physical pixels, no larger than this area less `inset`
    /// logical pixels and no smaller than `min` physical pixels.
    pub(crate) fn fit(&self, size: (f64, f64), scale: f64, inset: f64, min: f64) -> (f64, f64) {
        (
            (size.0 * scale).min((self.width - inset * scale).max(min)),
            (size.1 * scale).min((self.height - inset * scale).max(min)),
        )
    }
    /// This rectangle of a display with `scale` in tao's shared space: points on macOS,
    /// pixels elsewhere.
    pub(crate) fn global(self, scale: f64) -> Self {
        let scale = coordinate_scale(scale);
        Self {
            x: self.x / scale,
            y: self.y / scale,
            width: self.width / scale,
            height: self.height / scale,
        }
    }
    /// Moves and sizes a window to this rectangle of a display with `scale`.
    pub(crate) fn place(self, window: &tauri::WebviewWindow, scale: f64) -> tauri::Result<()> {
        let global = self.global(scale);
        let (position, size): (Position, Size) = if cfg!(target_os = "macos") {
            (
                LogicalPosition::new(global.x, global.y).into(),
                LogicalSize::new(global.width, global.height).into(),
            )
        } else {
            (
                PhysicalPosition::new(global.x, global.y).into(),
                PhysicalSize::new(global.width, global.height).into(),
            )
        };
        if cfg!(target_os = "macos") {
            // AppKit keeps the bottom-left corner through a resize.
            super::set_size(window, size)?;
            window.set_position(position)
        } else {
            // Windows rescales a window that moves onto a display with another DPI.
            window.set_position(position)?;
            super::set_size(window, size)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolbarPosition {
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolbarLayout {
    Compact,
    Full,
}

/// The toolbar window's logical size, expanded to make room for tooltips, errors and popups.
/// Sizes stay even so the bar's center does not move by a rounding pixel when it expands.
fn toolbar_size(layout: ToolbarLayout, position: ToolbarPosition, expanded: bool) -> (f64, f64) {
    use ToolbarLayout::{Compact, Full};
    use ToolbarPosition::Bottom;
    let (long, short) = TOOLBAR_SIZE;
    match (layout, position == Bottom, expanded) {
        (Full, true, false) => (long, short),
        (Full, true, true) => (long, 176.0),
        (Full, false, false) => (short, long),
        (Full, false, true) => (386.0, long),
        (Compact, true, false) => (224.0, 64.0),
        (Compact, true, true) => (420.0, 240.0),
        (Compact, false, false) => (64.0, 224.0),
        (Compact, false, true) => (400.0, 420.0),
    }
}

/// The toolbar window centered on one edge of the work area.
pub(crate) fn dock(
    position: ToolbarPosition,
    layout: ToolbarLayout,
    work: Rect,
    scale: f64,
    expanded: bool,
) -> Rect {
    let size = toolbar_size(layout, position, expanded);
    let margin = 8.0 * scale;
    let (width, height) = work.fit(size, scale, 16.0, 1.0);
    let x = match position {
        ToolbarPosition::Left => work.x + margin,
        ToolbarPosition::Right => work.x + work.width - margin - width,
        ToolbarPosition::Bottom => work.x + (work.width - width) / 2.0,
    };
    let y = match position {
        ToolbarPosition::Bottom => work.y + work.height - margin - height,
        _ => work.y + (work.height - height) / 2.0,
    };
    Rect {
        x,
        y,
        width,
        height,
    }
    .map(f64::round)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TrackingLayout {
    pub(crate) dock: Rect,
    pub(crate) window: Rect,
    pub(crate) scale: f64,
    /// See [`cursor_factor`].
    pub(crate) cursor_factor: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct ToolbarPointer {
    pub(crate) near: bool,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl TrackingLayout {
    /// The cursor in window CSS pixels while it is near the dock or, when the toolbar
    /// shows content beyond the bar (`expanded`), anywhere over its window.
    pub(crate) fn pointer_at(
        &self,
        x: f64,
        y: f64,
        margin: f64,
        expanded: bool,
    ) -> Option<ToolbarPointer> {
        let (x, y) = (x * self.cursor_factor, y * self.cursor_factor);
        let near = self.dock.contains(x, y, margin * self.scale);
        if !(near || expanded && self.window.contains(x, y, 0.0)) {
            return None;
        }
        Some(ToolbarPointer {
            near,
            x: (x - self.window.x) / self.scale,
            y: (y - self.window.y) / self.scale,
        })
    }
    /// Logical pixels the cursor must travel before `pointer_at` reports it.
    pub(crate) fn distance_to(&self, x: f64, y: f64, margin: f64, expanded: bool) -> f64 {
        let (x, y) = (x * self.cursor_factor, y * self.cursor_factor);
        let near = (self.dock.distance(x, y) / self.scale - margin).max(0.0);
        if expanded {
            near.min(self.window.distance(x, y) / self.scale)
        } else {
            near
        }
    }
}

/// A popover of physical `size` below or above the tray icon, whichever fits.
pub(crate) fn beside_icon(icon: Rect, work: Rect, size: (f64, f64), scale: f64) -> Rect {
    let margin = 4.0 * scale;
    let gap = 2.0 * scale;
    let min_x = work.x + margin;
    let max_x = (work.x + work.width - size.0 - margin).max(min_x);
    let min_y = work.y + margin;
    let max_y = (work.y + work.height - size.1 - margin).max(min_y);
    let below = icon.y + icon.height + gap;
    let above = icon.y - size.1 - gap;
    let prefer_below = icon.y + icon.height / 2.0 < work.y + work.height / 2.0;
    let (preferred, alternate) = if prefer_below {
        (below, above)
    } else {
        (above, below)
    };
    let y = if (min_y..=max_y).contains(&preferred) {
        preferred
    } else if (min_y..=max_y).contains(&alternate) {
        alternate
    } else {
        preferred.clamp(min_y, max_y)
    };
    let x = (icon.x + icon.width / 2.0 - size.0 / 2.0).clamp(min_x, max_x);
    Rect {
        x,
        y,
        width: size.0,
        height: size.1,
    }
    .map(f64::round)
}

/// A window of physical `size` centered 20 logical pixels below the top of the work area.
pub(crate) fn top_center(work: Rect, size: (f64, f64), scale: f64) -> Rect {
    Rect {
        x: work.x + (work.width - size.0) / 2.0,
        y: work.y + (20.0 * scale).min((work.height - size.1).max(0.0)),
        width: size.0,
        height: size.1,
    }
    .map(f64::floor)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every layout in every position.
    fn docks() -> impl Iterator<Item = (ToolbarLayout, ToolbarPosition)> {
        [ToolbarLayout::Compact, ToolbarLayout::Full]
            .into_iter()
            .flat_map(|layout| {
                [
                    ToolbarPosition::Left,
                    ToolbarPosition::Right,
                    ToolbarPosition::Bottom,
                ]
                .map(|position| (layout, position))
            })
    }
    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn capture_dock_preserves_native_coordinates_with_scaling_and_negative_origins() {
        let work = rect(-2520.0, 70.0, 2460.0, 1370.0);
        let origin = PhysicalPosition::new(-2560, 0);
        let scale = 2.0;
        for (layout, position) in docks() {
            let native = dock(position, layout, work, scale, false);
            let css = native.in_css(origin, scale);
            assert_eq!(css.x * scale + f64::from(origin.x), native.x);
            assert_eq!(css.y * scale + f64::from(origin.y), native.y);
            assert_eq!(css.width * scale, native.width);
            assert_eq!(css.height * scale, native.height);
        }
    }
    #[test]
    fn cursor_samples_use_window_css_coordinates_in_every_dock_position() {
        let scale = 2.0;
        let work = rect(-2880.0, 48.0, 2880.0, 1672.0);
        for (layout, position) in docks() {
            let docked = dock(position, layout, work, scale, false);
            for expanded in [false, true] {
                let window = dock(position, layout, work, scale, expanded);
                let tracking = TrackingLayout {
                    dock: docked,
                    window,
                    scale,
                    cursor_factor: 1.0,
                };
                let x = docked.x + 30.0 * scale;
                let y = docked.y + 30.0 * scale;
                let pointer = tracking.pointer_at(x, y, 20.0, expanded).unwrap();
                assert!(pointer.near);
                assert_eq!(pointer.x, (x - window.x) / scale);
                assert_eq!(pointer.y, (y - window.y) / scale);
                assert!(tracking
                    .pointer_at(1000.0, -1000.0, 20.0, expanded)
                    .is_none());
            }
            let window = dock(position, layout, work, scale, true);
            let tracking = TrackingLayout {
                dock: docked,
                window,
                scale,
                cursor_factor: 1.0,
            };
            let (x, y) = match position {
                ToolbarPosition::Left => (window.x + window.width - 30.0, window.y + 30.0),
                _ => (window.x + 30.0, window.y + 30.0),
            };
            // The tooltip stays hoverable without expanding the dock proximity area.
            assert!(!tracking.pointer_at(x, y, 20.0, true).unwrap().near);
            // With nothing beyond the bar, the empty part of the window is not tracked.
            assert!(tracking.pointer_at(x, y, 20.0, false).is_none());
            assert!(tracking.distance_to(x, y, 20.0, false) > 0.0);
            assert_eq!(tracking.distance_to(x, y, 20.0, true), 0.0);
        }
    }
    #[test]
    fn centers_the_toolbar_on_each_selected_edge() {
        let work = rect(0.0, 24.0, 1440.0, 836.0);
        assert_eq!(
            dock(
                ToolbarPosition::Bottom,
                ToolbarLayout::Full,
                work,
                1.0,
                false
            ),
            rect(330.0, 776.0, 780.0, 76.0)
        );
        assert_eq!(
            dock(ToolbarPosition::Left, ToolbarLayout::Full, work, 1.0, false),
            rect(8.0, 52.0, 76.0, 780.0)
        );
        assert_eq!(
            dock(
                ToolbarPosition::Right,
                ToolbarLayout::Full,
                work,
                1.0,
                false
            ),
            rect(1356.0, 52.0, 76.0, 780.0)
        );
    }
    #[test]
    fn the_compact_toolbar_docks_a_small_window_on_each_edge() {
        let work = rect(0.0, 24.0, 1440.0, 836.0);
        let compact =
            |position, expanded| dock(position, ToolbarLayout::Compact, work, 1.0, expanded);
        assert_eq!(
            compact(ToolbarPosition::Bottom, false),
            rect(608.0, 788.0, 224.0, 64.0)
        );
        assert_eq!(
            compact(ToolbarPosition::Bottom, true),
            rect(510.0, 612.0, 420.0, 240.0)
        );
        assert_eq!(
            compact(ToolbarPosition::Left, false),
            rect(8.0, 330.0, 64.0, 224.0)
        );
        assert_eq!(
            compact(ToolbarPosition::Left, true),
            rect(8.0, 232.0, 400.0, 420.0)
        );
        assert_eq!(
            compact(ToolbarPosition::Right, false),
            rect(1368.0, 330.0, 64.0, 224.0)
        );
        assert_eq!(
            compact(ToolbarPosition::Right, true),
            rect(1032.0, 232.0, 400.0, 420.0)
        );
    }
    #[test]
    fn the_full_toolbar_keeps_its_sizes() {
        let work = rect(0.0, 24.0, 1440.0, 836.0);
        let full = |position, expanded| {
            let docked = dock(position, ToolbarLayout::Full, work, 1.0, expanded);
            (docked.width, docked.height)
        };
        assert_eq!(full(ToolbarPosition::Bottom, false), (780.0, 76.0));
        assert_eq!(full(ToolbarPosition::Bottom, true), (780.0, 176.0));
        assert_eq!(full(ToolbarPosition::Left, false), (76.0, 780.0));
        assert_eq!(full(ToolbarPosition::Left, true), (386.0, 780.0));
        assert_eq!(full(ToolbarPosition::Right, false), (76.0, 780.0));
        assert_eq!(full(ToolbarPosition::Right, true), (386.0, 780.0));
    }
    #[test]
    fn error_panels_expand_inward_without_moving_the_toolbar() {
        let work = rect(0.0, 24.0, 1440.0, 836.0);
        for (layout, position) in docks() {
            let closed = dock(position, layout, work, 1.0, false);
            let open = dock(position, layout, work, 1.0, true);
            let center_x = |r: Rect| r.x + r.width / 2.0;
            let center_y = |r: Rect| r.y + r.height / 2.0;
            let anchor = |r: Rect| match position {
                ToolbarPosition::Left => (r.x, center_y(r)),
                ToolbarPosition::Right => (r.x + r.width, center_y(r)),
                ToolbarPosition::Bottom => (center_x(r), r.y + r.height),
            };
            assert_eq!(anchor(closed), anchor(open), "{layout:?} {position:?}");
        }
    }
    #[test]
    fn handles_scaled_negative_coordinates_and_short_displays() {
        let work = rect(-2880.0, 48.0, 2880.0, 1672.0);
        assert_eq!(
            dock(
                ToolbarPosition::Bottom,
                ToolbarLayout::Full,
                work,
                2.0,
                false
            ),
            rect(-2220.0, 1552.0, 1560.0, 152.0)
        );
        let small = rect(0.0, 0.0, 500.0, 450.0);
        let side = dock(
            ToolbarPosition::Left,
            ToolbarLayout::Full,
            small,
            1.0,
            false,
        );
        assert_eq!((side.y, side.height), (8.0, 434.0));
        let bottom = dock(
            ToolbarPosition::Bottom,
            ToolbarLayout::Full,
            small,
            1.0,
            false,
        );
        assert_eq!((bottom.x, bottom.width), (8.0, 484.0));
    }
    #[test]
    fn cursor_samples_are_scaled_from_the_primary_display_to_the_toolbar_display() {
        // A 1x display right of a 2x primary display, the toolbar docked left on it.
        let docked = rect(968.0, 348.0, 76.0, 744.0);
        let tracking = TrackingLayout {
            dock: docked,
            window: docked,
            scale: 1.0,
            cursor_factor: 0.5,
        };
        let pointer = tracking.pointer_at(2000.0, 800.0, 20.0, false).unwrap();
        assert_eq!((pointer.near, pointer.x, pointer.y), (true, 32.0, 52.0));
        assert!(tracking.pointer_at(1000.0, 400.0, 20.0, false).is_none());
    }
    #[test]
    fn distance_to_is_zero_where_the_pointer_is_reported() {
        // A 2x display: the dock inside a taller window that has room for a popover.
        let dock = rect(1000.0, 1800.0, 1560.0, 120.0);
        let window = rect(1000.0, 1600.0, 1560.0, 320.0);
        let tracking = TrackingLayout {
            dock,
            window,
            scale: 2.0,
            cursor_factor: 1.0,
        };
        for (x, y) in [(1100.0, 1850.0), (1100.0, 1700.0), (980.0, 1850.0)] {
            assert!(tracking.pointer_at(x, y, 20.0, true).is_some());
            assert_eq!(tracking.distance_to(x, y, 20.0, true), 0.0);
        }
        // 400 physical pixels left of the dock is 200 logical, less the 20 margin.
        assert_eq!(tracking.distance_to(600.0, 1850.0, 20.0, true), 180.0);
        // Above the window, the window edge is nearer than the dock's margin.
        assert_eq!(tracking.distance_to(1100.0, 1400.0, 20.0, true), 100.0);
        assert!(tracking.pointer_at(1100.0, 1400.0, 20.0, true).is_none());
        // With nothing shown beyond the bar, the room above it is not reported until the margin.
        assert!(tracking.pointer_at(1100.0, 1700.0, 20.0, false).is_none());
        assert_eq!(tracking.distance_to(1100.0, 1700.0, 20.0, false), 30.0);
        assert_eq!(tracking.distance_to(1100.0, 1400.0, 20.0, false), 180.0);
        assert!(tracking.pointer_at(1100.0, 1850.0, 20.0, false).is_some());
    }
    #[test]
    fn tao_coordinates_share_points_on_macos_and_pixels_elsewhere() {
        let external = rect(960.0, 0.0, 2560.0, 1440.0);
        let retina = rect(5120.0, 0.0, 1920.0, 1080.0);
        if cfg!(target_os = "macos") {
            assert_eq!(coordinate_scale(2.0), 2.0);
            assert_eq!(cursor_factor(1.0, 2.0), 0.5);
            assert_eq!(retina.global(2.0), rect(2560.0, 0.0, 960.0, 540.0));
        } else {
            assert_eq!(coordinate_scale(2.0), 1.0);
            assert_eq!(cursor_factor(1.0, 2.0), 1.0);
            assert_eq!(retina.global(2.0), retina);
        }
        assert_eq!(external.global(1.0), external);
    }
    #[test]
    fn the_cursor_selects_the_display_it_is_on_across_scales() {
        // A 2x primary display with a 1x display to its right.
        let monitors = [
            (rect(0.0, 0.0, 1920.0, 1080.0), 2.0),
            (rect(960.0, 0.0, 2560.0, 1440.0), 1.0),
        ];
        let primary = if cfg!(target_os = "macos") { 2.0 } else { 1.0 };
        assert_eq!(
            monitor_under_cursor((800.0, 600.0), primary, monitors),
            Some(0)
        );
        let far = if cfg!(target_os = "macos") {
            (4005.3359375, 2588.4609375)
        } else {
            (2002.0, 1294.0)
        };
        assert_eq!(monitor_under_cursor(far, primary, monitors), Some(1));
        assert_eq!(monitor_under_cursor((-1.0, 0.0), primary, monitors), None);
    }
    #[test]
    fn proximity_includes_a_margin_around_the_window() {
        let layout = rect(100.0, 200.0, 638.0, 76.0);
        assert!(layout.contains(100.0, 200.0, 0.0));
        assert!(layout.contains(737.0, 275.0, 0.0));
        assert!(!layout.contains(738.0, 275.0, 0.0));
        assert!(!layout.contains(99.0, 200.0, 0.0));
        assert!(layout.contains(80.0, 180.0, 20.0));
        assert!(layout.contains(757.0, 295.0, 20.0));
        assert!(!layout.contains(758.0, 295.0, 20.0));
        assert!(!layout.contains(400.0, 150.0, 20.0));
    }

    fn origin(rect: Rect) -> (f64, f64) {
        (rect.x, rect.y)
    }
    #[test]
    fn opens_below_top_bar_and_above_bottom_taskbar() {
        let work = rect(0.0, 24.0, 1440.0, 836.0);
        let top = rect(700.0, 0.0, 24.0, 24.0);
        let bottom = Rect { y: 860.0, ..top };
        assert_eq!(
            origin(beside_icon(top, work, (360.0, 316.0), 1.0)),
            (532.0, 28.0)
        );
        assert_eq!(
            origin(beside_icon(bottom, work, (360.0, 316.0), 1.0)),
            (532.0, 540.0)
        );
    }
    #[test]
    fn clamps_at_edges_and_handles_negative_monitor_origins_and_scaling() {
        let work = rect(-2880.0, 48.0, 2880.0, 1672.0);
        let left = rect(-2880.0, 0.0, 48.0, 48.0);
        let right = Rect { x: -48.0, ..left };
        assert_eq!(
            origin(beside_icon(left, work, (720.0, 632.0), 2.0)),
            (-2872.0, 56.0)
        );
        assert_eq!(
            origin(beside_icon(right, work, (720.0, 632.0), 2.0)),
            (-728.0, 56.0)
        );
    }
    #[test]
    fn keeps_side_taskbar_and_small_screen_positions_in_the_work_area() {
        let work = rect(40.0, 0.0, 600.0, 400.0);
        let icon = rect(0.0, 350.0, 40.0, 30.0);
        assert_eq!(
            origin(beside_icon(icon, work, (360.0, 316.0), 1.0)),
            (44.0, 32.0)
        );
        let tiny = Rect {
            width: 200.0,
            height: 200.0,
            ..work
        };
        assert_eq!(
            origin(beside_icon(icon, tiny, (360.0, 316.0), 1.0)),
            (44.0, 4.0)
        );
    }

    fn tutorial(work: Rect, scale: f64) -> Rect {
        top_center(work, work.fit(TUTORIAL_SIZE, scale, 0.0, 0.0), scale)
    }
    #[test]
    fn tutorial_sits_centered_below_the_top_of_the_work_area() {
        let work = rect(0.0, 24.0, 1440.0, 836.0);
        assert_eq!(tutorial(work, 1.0), rect(520.0, 44.0, 400.0, 330.0));
        let retina = rect(-2880.0, 48.0, 2880.0, 1672.0);
        assert_eq!(tutorial(retina, 2.0), rect(-1840.0, 88.0, 800.0, 660.0));
    }
    #[test]
    fn tutorial_rounds_fractional_scales_down_on_negative_origins() {
        let work = rect(-1921.0, 0.0, 1921.0, 1080.0);
        assert_eq!(tutorial(work, 1.25), rect(-1211.0, 25.0, 500.0, 412.0));
    }
    #[test]
    fn tutorial_shrinks_to_a_short_display_and_drops_its_top_gap() {
        let work = rect(100.0, 0.0, 300.0, 330.0);
        assert_eq!(tutorial(work, 1.0), rect(100.0, 0.0, 300.0, 330.0));
        let roomy = Rect {
            height: 340.0,
            ..work
        };
        assert_eq!(tutorial(roomy, 1.0).y, 10.0);
    }
}
