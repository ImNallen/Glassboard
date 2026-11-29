use super::{
    apply_windows, focus_drawing, geometry::Rect, keep_lazy_window, select_cursor_monitor,
    toolbar::position_toolbar, LiveOverlays, Surface,
};
use crate::{
    session::Mode,
    state::{report, snapshot, AppState},
    Result,
};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    Mutex, PoisonError,
};
use tauri::{Manager, Monitor, WebviewUrl, WebviewWindowBuilder, Wry};

fn configure_overlay(window: &tauri::WebviewWindow, surface: Surface) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        let native = window.gtk_window()?;
        if matches!(surface, Surface::Overlay(_)) {
            // Tao's input shape requires a native window even while the overlay is hidden.
            native.realize();
        }
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
        let ptr = window.ns_window()?;
        // Tauri supplies a live NSWindow. Setup runs on the main thread.
        let native = unsafe { &*(ptr as *const NSWindow) };
        native.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        // Every other surface floats above the drawing.
        native.setLevel(match surface {
            Surface::Overlay(_) => 25,
            _ => 26,
        });
    }
    #[cfg(target_os = "windows")]
    {
        let _ = surface;
        window.with_webview(|webview| {
            // SAFETY: Tauri runs this on the webview's thread with a live controller.
            if let Err(error) = unsafe { disable_browser_shortcuts(&webview.controller()) } {
                log::error!("Could not turn off browser shortcuts: {error}");
            }
        })?;
    }
    Ok(())
}
/// Without this, F5 reloads a window and clears its drawing, and Ctrl+P and Ctrl+F
/// open browser UI over the screen. Keys still reach the page for the user's bindings.
/// `AreBrowserAcceleratorKeysEnabled` would only apply from the next navigation, and
/// this window has already started loading.
#[cfg(target_os = "windows")]
unsafe fn disable_browser_shortcuts(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
) -> windows_core::Result<()> {
    use webview2_com::{
        AcceleratorKeyPressedEventHandler,
        Microsoft::Web::WebView2::Win32::ICoreWebView2AcceleratorKeyPressedEventArgs2,
    };
    use windows_core::Interface;
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        unsafe {
            args.cast::<ICoreWebView2AcceleratorKeyPressedEventArgs2>()?
                .SetIsBrowserAcceleratorKeyEnabled(false)
        }
    }));
    let mut token = 0;
    unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token) }
}
fn place_overlay(window: &tauri::WebviewWindow, monitor: &Monitor) -> tauri::Result<()> {
    Rect::monitor(monitor).place(window, monitor.scale_factor())
}
pub(crate) fn create_windows(app: &tauri::App) -> tauri::Result<()> {
    let monitors = app.available_monitors()?;
    for (index, monitor) in monitors.iter().enumerate() {
        let surface = Surface::Overlay(index);
        let window = window_builder(app, surface).build()?;
        place_overlay(&window, monitor)?;
        configure_overlay(&window, surface)?;
    }
    app.manage(LiveOverlays(AtomicUsize::new(monitors.len())));
    build_window(app, Surface::Toolbar)?;
    Ok(())
}

static SETUP_COMPLETE: AtomicBool = AtomicBool::new(false);
static CAPTURE_JOINED: AtomicBool = AtomicBool::new(false);
static CAPTURE_GENERATION: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn capture_window_ready() -> bool {
    CAPTURE_JOINED.load(SeqCst)
}

fn mark_capture_joined(surface: Surface, joined: bool) {
    if surface == Surface::Capture {
        CAPTURE_JOINED.store(joined, SeqCst);
    }
}

/// After this, `WebviewWindowBuilder::build` must run off the event-loop thread
/// on Windows or it deadlocks inside commands and handlers.
pub(crate) fn mark_setup_complete() {
    SETUP_COMPLETE.store(true, SeqCst);
}

fn build_window(
    app: &impl Manager<Wry>,
    surface: Surface,
) -> tauri::Result<tauri::WebviewWindow<Wry>> {
    let (width, height) = surface
        .size()
        .expect("ensure_window builds Capture, Toolbar, Settings, or Tutorial");
    let window = window_builder(app, surface)
        .inner_size(width, height)
        .build()?;
    #[cfg(target_os = "linux")]
    super::set_size(&window, tauri::LogicalSize::new(width, height))?;
    configure_overlay(&window, surface)?;
    mark_capture_joined(surface, true);
    Ok(window)
}

#[derive(Debug, PartialEq, Eq)]
enum LazyFinish {
    DestroyWithoutBump,
    Skip,
    Drop,
    Proceed,
}

fn lazy_finish_action(stale: bool, keep: bool) -> LazyFinish {
    match (stale, keep) {
        (true, false) => LazyFinish::DestroyWithoutBump,
        (true, true) => LazyFinish::Skip,
        (false, false) => LazyFinish::Drop,
        (false, true) => LazyFinish::Proceed,
    }
}

fn join_fixed_window(
    app: &tauri::AppHandle,
    surface: Surface,
    width: f64,
    height: f64,
) -> Result<()> {
    let Some(window) = surface.window(app) else {
        mark_capture_joined(surface, false);
        return Ok(());
    };
    #[cfg(target_os = "linux")]
    super::set_size(&window, tauri::LogicalSize::new(width, height))?;
    #[cfg(not(target_os = "linux"))]
    let _ = (width, height);
    configure_overlay(&window, surface)?;
    mark_capture_joined(surface, true);
    Ok(())
}

fn finish_lazy_window(
    app: &tauri::AppHandle,
    surface: Surface,
    size: Option<(f64, f64)>,
    generation: usize,
    after: impl FnOnce(&tauri::AppHandle, &tauri::WebviewWindow<Wry>) -> Result<()>,
) -> Result<()> {
    let state = snapshot(app);
    let stale = surface == Surface::Capture && CAPTURE_GENERATION.load(SeqCst) != generation;
    match lazy_finish_action(stale, keep_lazy_window(surface, &state)) {
        LazyFinish::DestroyWithoutBump => {
            mark_capture_joined(surface, false);
            if let Some(live) = surface.window(app) {
                live.destroy()?;
            }
            return Ok(());
        }
        LazyFinish::Skip => return Ok(()),
        LazyFinish::Drop => return Ok(drop_window(app, surface)?),
        LazyFinish::Proceed => {}
    }
    let needs_join = surface != Surface::Capture || !capture_window_ready();
    if needs_join {
        if let Some((width, height)) = size {
            join_fixed_window(app, surface, width, height)?;
        } else if surface == Surface::Capture {
            let (width, height) = surface
                .size()
                .expect("ensure_window builds Capture, Toolbar, Settings, or Tutorial");
            join_fixed_window(app, surface, width, height)?;
        }
    }
    let Some(live) = surface.window(app) else {
        mark_capture_joined(surface, false);
        return Ok(());
    };
    after(app, &live)
}

/// Build Settings, Tutorial, or Capture if missing. Safe during setup on this
/// thread; after setup, `build()` runs on a worker like `add_overlays`.
pub(crate) fn ensure_window(
    app: &tauri::AppHandle,
    surface: Surface,
    after: impl FnOnce(&tauri::AppHandle, &tauri::WebviewWindow<Wry>) -> Result<()> + Send + 'static,
) -> Result<()> {
    if surface.window(app).is_some() {
        return finish_lazy_window(app, surface, None, CAPTURE_GENERATION.load(SeqCst), after);
    }
    if !SETUP_COMPLETE.load(SeqCst) {
        let window = build_window(app, surface)?;
        return after(app, &window);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        static BUILDING: Mutex<()> = Mutex::new(());
        let _building = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
        let generation = CAPTURE_GENERATION.load(SeqCst);
        if surface.window(&app).is_some() {
            let handle = app.clone();
            let posted = app.run_on_main_thread(move || {
                if let Err(error) = finish_lazy_window(&handle, surface, None, generation, after) {
                    report(&handle, error);
                }
            });
            if let Err(error) = posted {
                report(&app, error);
            }
            return;
        }
        let (width, height) = surface
            .size()
            .expect("ensure_window builds Capture, Toolbar, Settings, or Tutorial");
        let handle = app.clone();
        let built = window_builder(&app, surface)
            .inner_size(width, height)
            .build()
            .and_then(|_| {
                app.run_on_main_thread(move || {
                    if let Err(error) = finish_lazy_window(
                        &handle,
                        surface,
                        Some((width, height)),
                        generation,
                        after,
                    ) {
                        report(&handle, error);
                    }
                })
            });
        if let Err(error) = built {
            report(&app, error);
        }
    });
    Ok(())
}

pub(crate) fn drop_window(app: &impl Manager<Wry>, surface: Surface) -> tauri::Result<()> {
    if surface == Surface::Capture {
        CAPTURE_GENERATION.fetch_add(1, SeqCst);
    }
    mark_capture_joined(surface, false);
    if let Some(window) = surface.window(app) {
        window.destroy()?;
    }
    Ok(())
}

/// Fit the drawing windows to the displays, which can change while Glassboard runs.
pub(crate) fn sync_overlays(app: &tauri::AppHandle) -> Result<()> {
    let monitors = app.available_monitors()?;
    let previous = app
        .state::<LiveOverlays>()
        .0
        .fetch_min(monitors.len(), SeqCst);
    for index in monitors.len()..previous {
        if let Some(window) = Surface::Overlay(index).window(app) {
            window.destroy()?;
        }
    }
    {
        let state = app.state::<AppState>();
        let mut state = state.0.lock().unwrap();
        if matches!(state.active_overlay, Surface::Overlay(index) if index >= monitors.len()) {
            state.active_overlay = Surface::Overlay(0);
        }
    }
    let live = previous.min(monitors.len());
    for (index, monitor) in monitors.iter().enumerate().take(live) {
        if let Some(window) = Surface::Overlay(index).window(app) {
            place_overlay(&window, monitor)?;
        }
    }
    let missing: Vec<_> = monitors.into_iter().enumerate().skip(live).collect();
    if !missing.is_empty() {
        add_overlays(app.clone(), missing);
    }
    Ok(())
}
/// Serializes building the drawing windows and the toolbar, so two builders never race for one label.
static BUILDING_SURFACES: Mutex<()> = Mutex::new(());
/// Building a window on the main thread deadlocks on Windows, so drawing windows
/// for new displays are built on another thread and join on the main thread.
fn add_overlays(app: tauri::AppHandle, missing: Vec<(usize, Monitor)>) {
    std::thread::spawn(move || {
        let _building = BUILDING_SURFACES
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for (index, monitor) in missing {
            let surface = Surface::Overlay(index);
            if surface.window(&app).is_some() {
                continue;
            }
            let handle = app.clone();
            let built = window_builder(&app, surface).build().and_then(|window| {
                app.run_on_main_thread(move || {
                    if let Err(error) = join_overlay(&handle, &window, index, &monitor) {
                        report(&handle, error);
                    }
                })
            });
            if let Err(error) = built {
                report(&app, error);
            }
        }
    });
}
fn join_overlay(
    app: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
    index: usize,
    monitor: &Monitor,
) -> Result<()> {
    place_overlay(window, monitor)?;
    configure_overlay(window, Surface::Overlay(index))?;
    let live = &app.state::<LiveOverlays>().0;
    // The displays changed again while this window was being built.
    if live
        .compare_exchange(index, index + 1, SeqCst, SeqCst)
        .is_err()
    {
        return Ok(window.destroy()?);
    }
    // A capture that started meanwhile owns the active surface.
    if snapshot(app).mode == Mode::Draw {
        select_cursor_monitor(app);
        position_toolbar(app)?;
    }
    apply_windows(app)?;
    focus_drawing(app);
    Ok(())
}

/// Drawing windows and the toolbar that have been on screen since they were built.
#[cfg(target_os = "macos")]
static SHOWN: Mutex<Vec<Surface>> = Mutex::new(Vec::new());
#[cfg(target_os = "macos")]
static REPLACEMENT_SCHEDULED: AtomicBool = AtomicBool::new(false);
/// Long enough for the webview that asked to hide to receive its reply first.
#[cfg(target_os = "macos")]
const REPLACEMENT_DELAY: std::time::Duration = std::time::Duration::from_secs(1);

/// Records that `surface` is on screen, so that hiding Glassboard replaces its webview.
pub(crate) fn note_shown(surface: Surface) {
    #[cfg(target_os = "macos")]
    {
        let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if !shown.contains(&surface) {
            shown.push(surface);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = surface;
}

/// WebKit never finishes making the layer buffers of a page that was shown and then hidden
/// volatile. It retries every 200 ms for as long as the window stays hidden, which wakes the
/// web content and GPU processes about 20 times a second and keeps the buffers in memory. A
/// page that was never shown has no such buffers, so a moment after Glassboard hides, each
/// shown drawing window and the toolbar are swapped for fresh hidden ones.
pub(crate) fn replace_shown_windows(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let idle = |app: &tauri::AppHandle| {
            let state = snapshot(app);
            state.mode == Mode::Hidden && state.capture.is_none()
        };
        if !idle(app)
            || SHOWN
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
            || REPLACEMENT_SCHEDULED.swap(true, SeqCst)
        {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(REPLACEMENT_DELAY);
            let handle = app.clone();
            let posted = app.run_on_main_thread(move || {
                REPLACEMENT_SCHEDULED.store(false, SeqCst);
                // Shown again meanwhile: the next hide replaces them.
                if !idle(&handle) {
                    return;
                }
                let shown =
                    std::mem::take(&mut *SHOWN.lock().unwrap_or_else(PoisonError::into_inner));
                for surface in shown {
                    // Gone with its display, or not rebuilt yet.
                    let Some(window) = surface.window(&handle) else {
                        continue;
                    };
                    match window.destroy() {
                        Ok(()) => rebuild(handle.clone(), surface),
                        Err(error) => report(&handle, error),
                    }
                }
            });
            if posted.is_err() {
                REPLACEMENT_SCHEDULED.store(false, SeqCst);
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

#[cfg(target_os = "macos")]
fn rebuild(app: tauri::AppHandle, surface: Surface) {
    std::thread::spawn(move || {
        let _building = BUILDING_SURFACES
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // `destroy` takes effect on a later turn of the event loop. A window still
        // present after that was built for a display change, so it stays.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while surface.window(&app).is_some() {
            if std::time::Instant::now() >= deadline {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut builder = window_builder(&app, surface);
        if let Some((width, height)) = surface.size() {
            builder = builder.inner_size(width, height);
        }
        let handle = app.clone();
        let built = builder.build().and_then(|window| {
            app.run_on_main_thread(move || {
                if let Err(error) = rejoin(&handle, &window, surface) {
                    report(&handle, error);
                }
            })
        });
        if let Err(error) = built {
            report(&app, error);
        }
    });
}

#[cfg(target_os = "macos")]
fn rejoin(app: &tauri::AppHandle, window: &tauri::WebviewWindow, surface: Surface) -> Result<()> {
    if let Surface::Overlay(index) = surface {
        let live = index < app.state::<LiveOverlays>().0.load(SeqCst);
        // The display went away while this window was being built.
        let Some(monitor) = live
            .then(|| app.available_monitors())
            .transpose()?
            .and_then(|monitors| monitors.into_iter().nth(index))
        else {
            return Ok(window.destroy()?);
        };
        place_overlay(window, &monitor)?;
    }
    configure_overlay(window, surface)?;
    // Drawing started again while this window was being built.
    if snapshot(app).mode == Mode::Draw {
        position_toolbar(app)?;
    }
    apply_windows(app)?;
    focus_drawing(app);
    Ok(())
}

fn window_builder<'a, M: Manager<Wry>>(
    manager: &'a M,
    surface: Surface,
) -> WebviewWindowBuilder<'a, Wry, M> {
    WebviewWindowBuilder::new(
        manager,
        surface.label(),
        WebviewUrl::App(
            format!(
                "index.html?surface={}&locale={}",
                surface.url(),
                crate::i18n::active_tag()
            )
            .into(),
        ),
    )
    .title(surface.title().render())
    // Drawing and controls should work on the click that activates their window.
    .accept_first_mouse(true)
    .transparent(true)
    .decorations(false)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .visible(false)
    // On Windows a webview built focused grabs focus while hidden, and its late
    // blur would close Settings right after show. Callers focus on show instead.
    .focused(!cfg!(windows))
}

#[cfg(test)]
mod tests {
    use super::{lazy_finish_action, LazyFinish};

    #[test]
    fn stale_callbacks_never_join_or_after() {
        assert_eq!(
            lazy_finish_action(true, false),
            LazyFinish::DestroyWithoutBump
        );
        assert_eq!(lazy_finish_action(true, true), LazyFinish::Skip);
        assert_eq!(lazy_finish_action(false, false), LazyFinish::Drop);
        assert_eq!(lazy_finish_action(false, true), LazyFinish::Proceed);
    }
}
