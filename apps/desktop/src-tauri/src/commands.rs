use crate::{
    i18n::{t, Text},
    preference_saves::PreferenceSaves,
    preferences::{GlobalShortcut, Preferences},
    session::{HistoryAvailability, Mode, Session, Transition, TutorialStep},
    state::{publish, report, snapshot, AppState},
    windows::{
        apply_windows, ensure_window, focus_drawing, raise_toolbar, retitle, select_cursor_monitor,
        settings::position_settings,
        sync_overlays, sync_tutorial,
        toolbar::{position_toolbar, Toolbar},
        Surface,
    },
    Result,
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{Emitter, Manager};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;

pub(crate) const REPOSITORY_URL: &str = "https://github.com/ImNallen/Glassboard";

/// The `action` command vocabulary. Transitions appear on the wire flat, by their own names.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Action {
    Capture,
    Undo,
    Redo,
    Clear,
    OpenGithub,
    ReportIssue,
    CheckForUpdates,
    InstallUpdate,
    Quit,
    #[serde(untagged)]
    Session(Transition),
}

/// Commands on system-wide shortcuts, which work even while Glassboard is hidden.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum GlobalCommand {
    Toggle,
    Capture,
}
impl GlobalCommand {
    pub(crate) const ALL: [Self; 2] = [Self::Toggle, Self::Capture];
    pub(crate) fn shortcut(self, preferences: &Preferences) -> Option<&GlobalShortcut> {
        match self {
            Self::Toggle => Some(&preferences.shortcut),
            Self::Capture => preferences.capture_shortcut.get(),
        }
    }
    fn perform(self, app: &tauri::AppHandle) -> Result<()> {
        match self {
            Self::Toggle => transition(app, Transition::Toggle),
            Self::Capture => perform(app, Action::Capture),
        }
    }
}

/// Whether the OS holds the global shortcuts. Settings suspends them while recording a
/// shortcut, since the OS would otherwise perform a bound combination before the webview sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ShortcutBinding {
    Bound,
    Suspended,
}
impl ShortcutBinding {
    /// The state a request moves to, or `None` when it is already there, so repeated
    /// requests register or unregister nothing twice.
    fn request(self, suspended: bool) -> Option<Self> {
        let target = if suspended {
            Self::Suspended
        } else {
            Self::Bound
        };
        (target != self).then_some(target)
    }
}
pub(crate) struct GlobalShortcuts(pub(crate) Mutex<ShortcutBinding>);
impl GlobalShortcuts {
    fn bound(&self) -> bool {
        *self.0.lock().unwrap() == ShortcutBinding::Bound
    }
}
#[tauri::command]
pub(crate) fn suspend_global_shortcuts(app: tauri::AppHandle, suspended: bool) -> Result<()> {
    let binding = app.state::<GlobalShortcuts>();
    let next = {
        let mut binding = binding.0.lock().unwrap();
        let Some(next) = binding.request(suspended) else {
            return Ok(());
        };
        *binding = next;
        next
    };
    match next {
        ShortcutBinding::Suspended => {
            // `unregister_all` holds the plugin's shortcut map locked while it waits for the
            // X11 hotkey thread, which needs that lock to deliver a pending press.
            let shortcuts = app.global_shortcut();
            let preferences = snapshot(&app).preferences;
            let bound: Vec<Shortcut> = GlobalCommand::ALL
                .into_iter()
                .filter_map(|command| command.shortcut(&preferences).map(GlobalShortcut::parsed))
                .filter(|&shortcut| shortcuts.is_registered(shortcut))
                .collect();
            shortcuts
                .unregister_multiple(bound)
                .map_err(|e| t!("Could not release the keybindings: {detail}", detail = e))
        }
        ShortcutBinding::Bound => {
            let unavailable = register_global_shortcuts(&app);
            app.state::<AppState>()
                .0
                .lock()
                .unwrap()
                .unavailable_shortcuts = unavailable;
            publish(&app)
        }
    }
}

pub(crate) fn perform(app: &tauri::AppHandle, action: Action) -> Result<()> {
    // Fixed URLs keep the webviews from opening arbitrary links.
    let open = |url: String| -> Result<()> { Ok(app.opener().open_url(url, None::<&str>)?) };
    match action {
        Action::Capture => {
            crate::capture::start(app).inspect_err(|error| crate::capture::fail(app, error.clone()))
        }
        Action::OpenGithub => open(REPOSITORY_URL.into()),
        Action::ReportIssue => open(format!("{REPOSITORY_URL}/issues/new")),
        Action::CheckForUpdates => {
            crate::updates::check(app);
            Ok(())
        }
        Action::InstallUpdate => {
            crate::updates::install(app);
            Ok(())
        }
        Action::Quit => {
            app.exit(0);
            Ok(())
        }
        Action::Undo | Action::Redo | Action::Clear => Ok(app.emit_to(
            snapshot(app).active_overlay.label(),
            "drawing-action",
            action,
        )?),
        Action::Session(session) => transition(app, session),
    }
}
pub(crate) fn transition(app: &tauri::AppHandle, transition: Transition) -> Result<()> {
    use Transition::*;
    if transition == DismissTutorial {
        let mut preferences = snapshot(app).preferences;
        preferences.tutorial_completed = true;
        update_preferences(app, preferences)?;
    }
    if matches!(transition, Settings | CloseSettings) {
        if transition == Settings {
            app.state::<AppState>()
                .0
                .lock()
                .unwrap()
                .transition(Settings);
            apply_windows(app)?;
            return ensure_window(app, Surface::Settings, |app, settings| {
                position_settings(app, settings)?;
                settings.show()?;
                settings.set_focus()?;
                Ok(())
            });
        }
        app.state::<AppState>()
            .0
            .lock()
            .unwrap()
            .transition(transition);
        apply_windows(app)?;
        // Recording ends with Settings, even if the webview never said so.
        suspend_global_shortcuts(app.clone(), false)?;
        return Ok(());
    }
    if (transition == Toggle && snapshot(app).mode == Mode::Hidden)
        || matches!(transition, Show | TutorialStart | ReplayTutorial)
    {
        sync_overlays(app)?;
        select_cursor_monitor(app);
        position_toolbar(app)?;
    }
    app.state::<AppState>()
        .0
        .lock()
        .unwrap()
        .transition(transition);
    apply_windows(app)?;
    if snapshot(app).tutorial == Some(TutorialStep::Done)
        && !snapshot(app).preferences.tutorial_completed
    {
        let mut preferences = snapshot(app).preferences;
        preferences.tutorial_completed = true;
        // Returning to work must still succeed if saving onboarding progress fails.
        if let Err(error) = update_preferences(app, preferences) {
            report(app, error);
        }
    }
    if matches!(transition, Toggle | Show | TutorialStart) {
        focus_drawing(app);
    }
    if matches!(
        snapshot(app).tutorial,
        Some(TutorialStep::Welcome | TutorialStep::Done)
    ) {
        if let Some(window) = Surface::Tutorial.window(app) {
            window.set_focus()?;
        }
    }
    Ok(())
}
#[tauri::command]
pub(crate) fn get_session(app: tauri::AppHandle) -> Session {
    snapshot(&app)
}
#[tauri::command]
pub(crate) fn action(app: tauri::AppHandle, action: Action) -> Result<()> {
    perform(&app, action)
}
#[tauri::command]
pub(crate) fn activate_overlay(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Result<()> {
    if let Some(overlay @ Surface::Overlay(_)) = Surface::parse(window.label()) {
        let changed = {
            let state = app.state::<AppState>();
            let mut state = state.0.lock().unwrap();
            let changed = state.active_overlay != overlay;
            state.active_overlay = overlay;
            changed
        };
        if changed {
            position_toolbar(&app)?;
            sync_tutorial(&app)?;
        }
        raise_toolbar(&app);
        publish(&app)?;
    }
    Ok(())
}
#[tauri::command]
pub(crate) fn report_history(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    availability: HistoryAvailability,
    advance_cycle: bool,
    annotation_session: u32,
) -> Result<()> {
    let Some(surface @ (Surface::Overlay(_) | Surface::Capture)) = Surface::parse(window.label())
    else {
        return Err(Text::untranslated(
            "Only drawing windows can report history",
        ));
    };
    app.state::<AppState>().0.lock().unwrap().record_history(
        surface,
        availability,
        annotation_session,
        advance_cycle,
    );
    publish(&app)
}
#[tauri::command]
pub(crate) fn expand_toolbar(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    expanded: bool,
) -> Result<()> {
    if Surface::parse(window.label()) != Some(Surface::Toolbar) {
        return Err(Text::untranslated("Only the toolbar can resize itself"));
    }
    // The window already has room; this only changes where it takes the cursor.
    app.state::<Toolbar>().set_expanded(expanded);
    Ok(())
}
/// Whether Glassboard opens at login. The OS holds this setting, so it can change outside the app.
#[tauri::command]
pub(crate) fn get_autostart(app: tauri::AppHandle) -> Result<bool> {
    #[cfg(target_os = "macos")]
    {
        Ok(login_item(&app)?.is_enabled())
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        app.autolaunch()
            .is_enabled()
            .map_err(|e| t!("Could not read the login item: {detail}", detail = e))
    }
}
#[tauri::command]
pub(crate) fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<bool> {
    #[cfg(target_os = "macos")]
    {
        let item = login_item(&app)?;
        item.set_enabled(enabled)
            .map_err(|e| t!("Could not change the login item: {detail}", detail = e))?;
        if enabled && !crate::autostart::approved(&item.agent) {
            return Err(t!("macOS keeps Glassboard from opening at login. Allow it under System Settings > General > Login Items & Extensions"));
        }
        Ok(item.is_enabled())
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let launcher = app.autolaunch();
        if enabled {
            launcher.enable()
        } else {
            launcher.disable()
        }
        .map_err(|e| t!("Could not change the login item: {detail}", detail = e))?;
        launcher
            .is_enabled()
            .map_err(|e| t!("Could not read the login item: {detail}", detail = e))
    }
}
#[cfg(target_os = "macos")]
fn login_item(app: &tauri::AppHandle) -> Result<crate::autostart::LoginItem> {
    let agents = app.path().home_dir()?.join("Library/LaunchAgents");
    let identifier = app.config().identifier.clone();
    Ok(crate::autostart::LoginItem {
        agent: agents.join(format!("{identifier}.plist")),
        legacy: agents.join(format!("{}.plist", app.package_info().name)),
        identifier,
        executable: std::env::current_exe()?,
    })
}
#[cfg(target_os = "macos")]
pub(crate) fn repair_login_item(app: &tauri::AppHandle) -> Result<()> {
    login_item(app)?
        .repair()
        .map_err(|e| t!("Could not repair the login item: {detail}", detail = e))
}
fn register(
    app: &tauri::AppHandle,
    command: GlobalCommand,
    shortcut: &GlobalShortcut,
) -> Result<()> {
    app.global_shortcut()
        .on_shortcut(shortcut.parsed(), move |app, _, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            // On X11 this runs on the hotkey thread, which the main thread waits for while
            // (un)registering, so a window call here would deadlock.
            let handle = app.clone();
            if let Err(e) = app.run_on_main_thread(move || {
                if let Err(e) = command.perform(&handle) {
                    report(&handle, e);
                }
            }) {
                report(app, e);
            }
        })
        .map_err(|e| {
            t!(
                "Could not register {shortcut}: {detail}",
                shortcut = shortcut.as_str(),
                detail = e
            )
        })
}
/// Registers every bound global shortcut and returns the commands whose shortcut failed.
pub(crate) fn register_global_shortcuts(app: &tauri::AppHandle) -> Vec<GlobalCommand> {
    let preferences = snapshot(app).preferences;
    GlobalCommand::ALL
        .into_iter()
        .filter(|&command| {
            command.shortcut(&preferences).is_some_and(|shortcut| {
                register(app, command, shortcut)
                    .inspect_err(|error| log::error!("{error}"))
                    .is_err()
            })
        })
        .collect()
}
/// Parsed here rather than by Tauri, which would prefix the messages Settings shows.
#[tauri::command]
pub(crate) fn set_preferences(app: tauri::AppHandle, preferences: serde_json::Value) -> Result<()> {
    let preferences = Preferences::parse(preferences).map_err(Text::untranslated)?;
    update_preferences(&app, preferences)
}
pub(crate) fn update_preferences(app: &tauri::AppHandle, preferences: Preferences) -> Result<()> {
    let old = snapshot(app).preferences;
    if preferences == old {
        return Ok(());
    }
    let parsed = |command: GlobalCommand, preferences| {
        command.shortcut(preferences).map(GlobalShortcut::parsed)
    };
    let changed: Vec<_> = GlobalCommand::ALL
        .into_iter()
        .filter(|&command| parsed(command, &preferences) != parsed(command, &old))
        .collect();
    let saves = app.state::<PreferenceSaves>();
    // Suspended shortcuts are registered on resume, from whatever the preferences hold then.
    let rebound = !changed.is_empty() && app.state::<GlobalShortcuts>().bound();
    if rebound {
        rebind(app, &saves, &changed, &old, &preferences)?;
    }
    let reposition = old.toolbar_position != preferences.toolbar_position
        || old.toolbar_layout != preferences.toolbar_layout;
    {
        let state = app.state::<AppState>();
        let mut state = state.0.lock().unwrap();
        state.preferences = preferences.clone();
        // Each changed command now holds its new shortcut, or none.
        state
            .unavailable_shortcuts
            .retain(|command| !changed.contains(command));
    }
    if old.language != preferences.language {
        crate::i18n::activate(&preferences.language);
        crate::updates::publish(app);
        retitle(app);
    }
    if !rebound {
        saves.queue(preferences)?;
    }
    if reposition {
        position_toolbar(app)?;
    }
    publish(app)
}
/// Moves each changed command to its new shortcut: registers the new ones, saves, then
/// unregisters the old ones. Any failure undoes every step taken so far.
fn rebind(
    app: &tauri::AppHandle,
    saves: &PreferenceSaves,
    changed: &[GlobalCommand],
    old: &Preferences,
    new: &Preferences,
) -> Result<()> {
    let shortcuts = app.global_shortcut();
    let taken: Vec<Shortcut> = changed
        .iter()
        .filter_map(|command| command.shortcut(new).map(GlobalShortcut::parsed))
        .collect();
    let mut registered = Vec::new();
    let mut unregistered = Vec::new();
    let mut saved = false;
    let result = (|| -> Result<()> {
        // A shortcut moving to another command is already registered here, so free it first.
        for &command in changed {
            if let Some(shortcut) = command.shortcut(old) {
                if taken.contains(&shortcut.parsed()) && shortcuts.is_registered(shortcut.parsed())
                {
                    shortcuts.unregister(shortcut.parsed())?;
                    unregistered.push((command, shortcut));
                }
            }
        }
        for &command in changed {
            if let Some(shortcut) = command.shortcut(new) {
                register(app, command, shortcut)?;
                registered.push(shortcut.parsed());
            }
        }
        saves
            .save_now(new.clone())
            .map_err(|e| t!("Could not save preferences: {detail}", detail = e))?;
        saved = true;
        for &command in changed {
            let Some(shortcut) = command.shortcut(old) else {
                continue;
            };
            // A saved shortcut that another app already held at launch was never
            // registered, and Windows refuses to unregister it. Skip it so the user
            // can always move to a shortcut that works.
            if taken.contains(&shortcut.parsed()) || !shortcuts.is_registered(shortcut.parsed()) {
                continue;
            }
            shortcuts.unregister(shortcut.parsed())?;
            unregistered.push((command, shortcut));
        }
        Ok(())
    })();
    if result.is_err() {
        for shortcut in registered {
            let _ = shortcuts.unregister(shortcut);
        }
        for (command, shortcut) in unregistered {
            if let Err(error) = register(app, command, shortcut) {
                report(app, error);
            }
        }
        if saved {
            if let Err(error) = saves.save_now(old.clone()) {
                report(
                    app,
                    t!("Could not restore preferences: {detail}", detail = error),
                );
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actions_keep_their_wire_names() {
        let parse = |name: &str| serde_json::from_value::<Action>(name.into());
        assert_eq!(parse("check-for-updates").unwrap(), Action::CheckForUpdates);
        assert_eq!(parse("install-update").unwrap(), Action::InstallUpdate);
        assert_eq!(
            parse("cancel-capture").unwrap(),
            Action::Session(Transition::CancelCapture)
        );
        assert!(parse("interact").is_err());
        assert_eq!(serde_json::to_value(Action::Clear).unwrap(), "clear");
    }
    #[test]
    fn suspending_and_resuming_shortcuts_converge_without_repeating_a_step() {
        use ShortcutBinding::*;
        assert_eq!(Bound.request(true), Some(Suspended));
        assert_eq!(Suspended.request(true), None);
        assert_eq!(Suspended.request(false), Some(Bound));
        assert_eq!(Bound.request(false), None);
    }
    #[test]
    fn global_commands_keep_their_wire_names() {
        assert_eq!(
            serde_json::to_value(GlobalCommand::ALL).unwrap(),
            serde_json::json!(["toggle", "capture"])
        );
    }
}
