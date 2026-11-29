use super::{
    cursor_scale,
    geometry::{cursor_factor, dock, Rect, ToolbarPointer, TrackingLayout},
    Surface,
};
use crate::{state::snapshot, Result};
use std::{
    sync::{Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};

/// Logical distance from the dock within which the collapsed toolbar expands.
const TOOLBAR_REVEAL_MARGIN: f64 = 20.0;
/// Sampling period while the cursor is over or beside the toolbar.
const NEAR_INTERVAL: Duration = Duration::from_millis(16);
/// Longest wait between samples while the cursor is far away. Each sample wakes the main
/// thread, so drawing mode at rest would otherwise wake Glassboard 120 times a second.
const FAR_INTERVAL: Duration = Duration::from_millis(100);
/// How long the toolbar's reveal and tooltip timers take, at most, to settle under a still cursor.
const SETTLE_TIME: Duration = Duration::from_secs(1);
/// Sampling period for a cursor resting on the toolbar once it has settled.
const RESTING_INTERVAL: Duration = Duration::from_millis(50);
/// Logical pixels per second a cursor heading for the toolbar is assumed not to exceed.
/// A faster flick reveals the toolbar at most `FAR_INTERVAL` late.
const CURSOR_SPEED: f64 = 4000.0;

/// How long the cursor, `distance` logical pixels away, needs to reach the toolbar.
fn next_sample(distance: Option<f64>) -> Duration {
    distance.map_or(FAR_INTERVAL, |distance| {
        let seconds = (distance / CURSOR_SPEED).min(FAR_INTERVAL.as_secs_f64());
        Duration::from_secs_f64(seconds.max(0.0)).max(NEAR_INTERVAL)
    })
}

/// Decides which cursor samples reach the toolbar webview and when to sample next.
struct PointerSampler {
    sent: Option<ToolbarPointer>,
    moved_at: Instant,
}
impl PointerSampler {
    fn new(now: Instant) -> Self {
        Self {
            sent: None,
            moved_at: now,
        }
    }
    /// The sample to send, if any, and the wait before the next one. `distance` is how far
    /// the cursor is from where `pointer` starts being reported, when it is known.
    fn sample(
        &mut self,
        pointer: Option<ToolbarPointer>,
        distance: Option<f64>,
        now: Instant,
    ) -> (Option<Option<ToolbarPointer>>, Duration) {
        if pointer != self.sent {
            self.moved_at = now;
        }
        // Repeat nearby samples while the toolbar settles: revealing it can put a
        // button under a stationary cursor without generating pointerenter.
        // Resizing moves the window, so the next sample differs anyway.
        let settling = now.duration_since(self.moved_at) < SETTLE_TIME;
        let send = (pointer != self.sent || (pointer.is_some() && settling)).then_some(pointer);
        self.sent = pointer;
        let wait = if pointer.is_some() && !settling {
            RESTING_INTERVAL
        } else {
            next_sample(distance)
        };
        (send, wait)
    }
    /// Tracking stopped. Returns whether the toolbar needs to hear that the cursor left.
    fn stop(&mut self) -> bool {
        self.sent.take().is_some()
    }
}

/// Toolbar window state shared with the cursor-tracking thread.
#[derive(Default)]
pub(crate) struct Toolbar {
    state: Mutex<ToolbarState>,
    /// Wakes the sleeping tracker when drawing starts.
    wake: Condvar,
}
#[derive(Default)]
struct ToolbarState {
    /// The toolbar shows a tooltip, popup or error beyond the bar, so its whole window
    /// takes the cursor. The window always has room for them: resizing it on every
    /// tooltip flashed a frame of the old layout, top-aligned, before the webview caught up.
    expanded: bool,
    /// Physical window and dock bounds for focus-independent cursor tracking.
    layout: Option<TrackingLayout>,
    /// Tracking runs only while drawing.
    active: bool,
}
impl Toolbar {
    fn lock(&self) -> MutexGuard<'_, ToolbarState> {
        self.state.lock().unwrap()
    }
    pub(crate) fn set_active(&self, active: bool) {
        let mut state = self.lock();
        if state.active != active {
            state.active = active;
            self.wake.notify_one();
        }
    }
    /// Lets the tracker pass the cursor through the empty part of the window, or not, at once.
    pub(crate) fn set_expanded(&self, expanded: bool) {
        let mut state = self.lock();
        if state.expanded != expanded {
            state.expanded = expanded;
            self.wake.notify_one();
        }
    }
}

pub(crate) fn position_toolbar(app: &tauri::AppHandle) -> Result<()> {
    let state = snapshot(app);
    if let (Some(overlay), Some(window)) = (
        state.active_overlay.window(app),
        Surface::Toolbar.window(app),
    ) {
        if let Some(monitor) = overlay.current_monitor()? {
            let work = Rect::work_area(&monitor);
            let scale = monitor.scale_factor();
            let position = state.preferences.toolbar_position;
            let bar = state.preferences.toolbar_layout;
            let toolbar = app.state::<Toolbar>();
            let layout = dock(position, bar, work, scale, true);
            layout.place(&window, scale)?;
            // Popover space must not enlarge the cursor-proximity area: otherwise
            // moving away into the transparent part of the window keeps it open.
            toolbar.lock().layout = Some(TrackingLayout {
                dock: dock(position, bar, work, scale, false),
                window: layout,
                scale,
                cursor_factor: cursor_factor(scale, cursor_scale(app)),
            });
        }
    }
    Ok(())
}
/// Poll across native windows so hover does not depend on activating the webview.
pub(crate) fn watch_toolbar_proximity(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let toolbar = app.state::<Toolbar>();
        let mut sampler = PointerSampler::new(Instant::now());
        // Whether the window last let clicks through to the drawing below; unknown after a pause,
        // since the toolbar window may have been replaced meanwhile.
        let mut passing_through = None;
        loop {
            let mut state = toolbar.lock();
            while !state.active {
                passing_through = None;
                if sampler.stop() {
                    let _ = app.emit_to(
                        Surface::Toolbar.label(),
                        "toolbar-pointer",
                        Option::<ToolbarPointer>::None,
                    );
                }
                state = toolbar.wake.wait(state).unwrap();
            }
            let (layout, expanded) = (state.layout, state.expanded);
            drop(state);
            // Cursor position in toolbar CSS pixels, even when the canvas owns keyboard focus.
            let sample = layout.zip(app.cursor_position().ok());
            let pointer = sample.and_then(|(layout, cursor)| {
                layout.pointer_at(cursor.x, cursor.y, TOOLBAR_REVEAL_MARGIN, expanded)
            });
            let distance = sample.map(|(layout, cursor)| {
                layout.distance_to(cursor.x, cursor.y, TOOLBAR_REVEAL_MARGIN, expanded)
            });
            // The window keeps room for tooltips and popups, so the drawing below gets the
            // cursor except where the toolbar reports it. The reveal margin turns the bar
            // back on before the cursor arrives. Without a cursor sample, the window stays clickable.
            let pass_through = sample.is_some() && pointer.is_none();
            if passing_through != Some(pass_through) {
                if let Some(window) = Surface::Toolbar.window(&app) {
                    if window.set_ignore_cursor_events(pass_through).is_ok() {
                        passing_through = Some(pass_through);
                    }
                }
            }
            let (send, wait) = sampler.sample(pointer, distance, Instant::now());
            if let Some(pointer) = send {
                let _ = app.emit_to(Surface::Toolbar.label(), "toolbar-pointer", pointer);
            }
            let state = toolbar.lock();
            if state.active {
                let _ = toolbar.wake.wait_timeout(state, wait).unwrap();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{
        next_sample, Duration, Instant, PointerSampler, ToolbarPointer, CURSOR_SPEED, FAR_INTERVAL,
        NEAR_INTERVAL, RESTING_INTERVAL, SETTLE_TIME,
    };
    #[test]
    fn a_resting_cursor_is_sent_until_the_toolbar_settles() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let over = |x| {
            Some(ToolbarPointer {
                near: true,
                x,
                y: 10.0,
            })
        };
        let mut sampler = PointerSampler::new(start);
        // Far away: nothing to send, and the next sample waits for the cursor to get there.
        assert_eq!(
            sampler.sample(None, Some(400.0), at(0)),
            (None, FAR_INTERVAL)
        );
        // Arriving, and resting while the toolbar reveals: every sample is sent.
        assert_eq!(
            sampler.sample(over(5.0), Some(0.0), at(100)),
            (Some(over(5.0)), NEAR_INTERVAL)
        );
        assert_eq!(
            sampler.sample(over(5.0), Some(0.0), at(600)),
            (Some(over(5.0)), NEAR_INTERVAL)
        );
        // Settled: the same sample is not sent again, and sampling slows down.
        let settled = 100 + SETTLE_TIME.as_millis() as u64;
        assert_eq!(
            sampler.sample(over(5.0), Some(0.0), at(settled)),
            (None, RESTING_INTERVAL)
        );
        // Moving again is sent at once.
        assert_eq!(
            sampler.sample(over(9.0), Some(0.0), at(settled + 50)),
            (Some(over(9.0)), NEAR_INTERVAL)
        );
        // Leaving is sent once.
        assert_eq!(
            sampler.sample(None, Some(30.0), at(settled + 60)),
            (Some(None), NEAR_INTERVAL)
        );
        assert_eq!(sampler.sample(None, Some(30.0), at(settled + 80)).0, None);
        // Stopping reports a cursor that was over the toolbar.
        sampler.sample(over(1.0), Some(0.0), at(settled + 100));
        assert!(sampler.stop());
        assert!(!sampler.stop());
    }
    #[test]
    fn samples_slow_down_only_as_far_as_the_cursor_could_travel() {
        assert_eq!(next_sample(None), FAR_INTERVAL);
        assert_eq!(next_sample(Some(0.0)), NEAR_INTERVAL);
        assert_eq!(
            next_sample(Some(CURSOR_SPEED / 16.0)),
            Duration::from_micros(62_500)
        );
        assert_eq!(next_sample(Some(f64::MAX)), FAR_INTERVAL);
        assert_eq!(next_sample(Some(f64::NAN)), FAR_INTERVAL);
    }
}
