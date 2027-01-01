use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    App, AppContext as _, Bounds, Task, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use lapcraft_app::analytics::{AnalyticsSender, PostHogSender, install_crash_reporter};
use lapcraft_app::secrets::SecretStore;
use lapcraft_app::{
    BuildInfo, CaptureConfig, CaptureRuntime, Catalog, CommunitySession, HttpTransport,
    PS5_ADDRESS_NOTICE, PublishRuntime, ReceiveEvent, ReceiveRuntime, TelemetryUiState,
    UreqTransport, capture_config_from_settings, ps5_configured, sync_receive,
};
use lapcraft_platform::{
    ActivationPolicy, ConnectionMenuState, InstallError, InstallPlan, InstanceBridge,
    InstanceCommand, MenuAction, MenuState, RelaunchCommand, SingleInstance, StatusItem,
    SystemActivationPolicy, UpdateTransport, recover_interrupted_update, system_status_item,
};
use lapcraft_storage::{AppPaths, DriverProfileStore, Settings};

use crate::app::{AppState, NoticeKind, QuitWarningKind};

pub(crate) const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

fn window_icon() -> Option<Arc<image::RgbaImage>> {
    let bytes = include_bytes!("../../../../docs/branding/ic_launcher_playstore.png");
    image::load_from_memory(bytes)
        .ok()
        .map(|image| Arc::new(image.to_rgba8()))
}

#[derive(Clone)]
pub(crate) struct ActivationConfig {
    pub(crate) policy: Arc<dyn ActivationPolicy>,
    pub(crate) hide_from_dock_supported: bool,
}

impl ActivationConfig {
    pub(crate) fn system() -> Self {
        Self {
            policy: Arc::new(SystemActivationPolicy::new()),
            hide_from_dock_supported: cfg!(target_os = "macos"),
        }
    }

    #[cfg(test)]
    pub(crate) fn noop() -> Self {
        Self {
            policy: Arc::new(SystemActivationPolicy::noop()),
            hide_from_dock_supported: cfg!(target_os = "macos"),
        }
    }
}

#[cfg(test)]
pub(crate) use lapcraft_platform::UnavailableStatusItem as NoopStatusItem;

pub(crate) type UpdatePlanResolver =
    Arc<dyn Fn(&Path) -> Result<InstallPlan, InstallError> + Send + Sync>;
pub(crate) type UpdateClock = Arc<dyn Fn() -> i64 + Send + Sync>;

#[derive(Clone)]
pub(crate) struct UpdateEnvironment {
    pub(crate) build: BuildInfo,
    pub(crate) transport: Arc<dyn UpdateTransport>,
    pub(crate) resolve_plan: UpdatePlanResolver,
    pub(crate) now_ms: UpdateClock,
}

impl UpdateEnvironment {
    #[cfg(not(test))]
    pub(crate) fn system() -> Self {
        Self {
            build: BuildInfo::current(),
            transport: Arc::new(lapcraft_platform::UreqUpdateTransport::new()),
            resolve_plan: Arc::new(InstallPlan::for_current_app),
            now_ms: Arc::new(unix_time_ms),
        }
    }

    #[cfg(test)]
    pub(crate) fn disabled_for_tests() -> Self {
        let mut build = BuildInfo::current();
        build.public_key_b64 = "";
        build.update_feed_url = "";
        Self {
            build,
            transport: Arc::new(TestUpdateTransport),
            resolve_plan: Arc::new(|_| {
                Ok(InstallPlan::PackageManagerOwned {
                    manager: "test".to_owned(),
                })
            }),
            now_ms: Arc::new(unix_time_ms),
        }
    }
}

fn unix_time_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

#[cfg(test)]
struct TestUpdateTransport;

#[cfg(test)]
impl lapcraft_platform::UpdateTransport for TestUpdateTransport {
    fn get(
        &self,
        _request: &lapcraft_platform::UpdateRequest,
    ) -> Result<lapcraft_platform::UpdateResponse, String> {
        Err("update transport is disabled in tests".to_owned())
    }
}

type PendingNotice = (String, NoticeKind);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ShellCommand {
    OpenWindow,
    FocusWindow,
    OpenFiles(Vec<PathBuf>),
    OpenUrl(String),
    QuitRequested,
    CloseRequested,
    Connect,
    Disconnect,
    CaptureLap,
    CancelCapture,
    Relaunch(RelaunchCommand),
}

pub(crate) struct AppServices {
    pub(crate) paths: AppPaths,
    pub(crate) catalog: Arc<Catalog>,
    pub(crate) runtime: Arc<CaptureRuntime>,
    pub(crate) receive: Arc<ReceiveRuntime>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) community_session: Arc<CommunitySession>,
    pub(crate) publish_runtime: OnceLock<Arc<PublishRuntime>>,
    pub(crate) activation: ActivationConfig,
    pub(crate) status: Arc<dyn StatusItem>,
    pub(crate) analytics: Option<Arc<dyn AnalyticsSender>>,
    pub(crate) commands: Sender<ShellCommand>,
    pub(crate) command_rx: Mutex<Receiver<ShellCommand>>,
    pub(crate) update: UpdateEnvironment,
}

impl AppServices {
    pub(crate) fn new(
        paths: AppPaths,
        secrets: Arc<dyn SecretStore>,
        runtime: Arc<CaptureRuntime>,
        activation: ActivationConfig,
        status: Arc<dyn StatusItem>,
    ) -> Self {
        let (commands, command_rx) = mpsc::channel();
        let community_session = Arc::new(CommunitySession::new(secrets.clone()));
        Self {
            paths,
            catalog: Arc::new(Catalog::new()),
            runtime,
            receive: Arc::new(ReceiveRuntime::new()),
            secrets,
            community_session,
            publish_runtime: OnceLock::new(),
            activation,
            status,
            analytics: None,
            commands,
            command_rx: Mutex::new(command_rx),
            update: {
                #[cfg(test)]
                {
                    UpdateEnvironment::disabled_for_tests()
                }
                #[cfg(not(test))]
                {
                    UpdateEnvironment::system()
                }
            },
        }
    }

    pub(crate) fn publish_runtime(
        &self,
        api: Arc<dyn lapcraft_community::CommunityApi>,
    ) -> Arc<PublishRuntime> {
        self.publish_runtime
            .get_or_init(|| {
                Arc::new(PublishRuntime::new(
                    self.paths.clone(),
                    api,
                    self.community_session.clone(),
                ))
            })
            .clone()
    }

    #[cfg(test)]
    pub(crate) fn with_update(mut self, update: UpdateEnvironment) -> Self {
        self.update = update;
        self
    }

    pub(crate) fn system(paths: AppPaths, secrets: Arc<dyn SecretStore>) -> Self {
        let transport: Arc<dyn HttpTransport> = Arc::new(UreqTransport::new());
        let build = BuildInfo::current();
        let analytics: Arc<dyn AnalyticsSender> = Arc::new(PostHogSender::from_build_env(
            transport,
            build.channel.as_str(),
        ));
        install_crash_reporter(analytics.clone());
        let mut services = Self::new(
            paths,
            secrets,
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::system(),
            system_status_item(),
        );
        services.analytics = Some(analytics);
        services
    }

    pub(crate) fn try_recv_command(&self) -> Option<ShellCommand> {
        self.command_rx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .try_recv()
            .ok()
    }
}

pub(crate) trait InstanceSource {
    fn try_recv(&self) -> Option<InstanceCommand>;

    fn owns_bridge(&self) -> bool {
        false
    }
}

impl InstanceSource for InstanceBridge {
    fn try_recv(&self) -> Option<InstanceCommand> {
        InstanceBridge::try_recv(self)
    }

    fn owns_bridge(&self) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellOs {
    MacOs,
    Linux,
}

impl ShellOs {
    pub(crate) fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseDecision {
    Allow,
    Warn,
}

pub(crate) fn close_decision(
    os: ShellOs,
    last_window: bool,
    capture_connected: bool,
) -> CloseDecision {
    match (os, last_window, capture_connected) {
        (ShellOs::Linux, true, true) => CloseDecision::Warn,
        _ => CloseDecision::Allow,
    }
}

pub(crate) fn capture_active(runtime: &CaptureRuntime) -> bool {
    let snapshot = runtime.snapshot();
    let pending_capture =
        runtime.is_running() && snapshot.capture_state == lapcraft_domain::CaptureState::Capturing;
    snapshot.connected || pending_capture
}

pub(crate) fn instance_bridge_path(paths: &AppPaths) -> PathBuf {
    paths.cache_dir.join("instance.sock")
}

pub(crate) fn update_staging_root(paths: &AppPaths) -> PathBuf {
    paths.data_dir.join("updates")
}

pub(crate) fn recover_update_on_startup(
    paths: &AppPaths,
    resolve: impl FnOnce(&Path) -> Result<InstallPlan, InstallError>,
) -> Result<(), String> {
    let staging_root = update_staging_root(paths);
    clean_partial_downloads(&staging_root).map_err(|error| error.to_string())?;
    let plan = resolve(&staging_root).map_err(|error| error.to_string())?;
    recover_interrupted_update(&plan).map_err(|error| error.to_string())
}

fn clean_partial_downloads(staging_root: &Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(staging_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().ends_with(".partial") {
            continue;
        }
        match std::fs::remove_file(entry.path()) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub(crate) fn launch_command(args: Vec<PathBuf>) -> InstanceCommand {
    if args.is_empty() {
        InstanceCommand::Focus
    } else {
        InstanceCommand::OpenFiles(args)
    }
}

pub(crate) fn register_app_quit(cx: &App, services: &Arc<AppServices>) {
    let services = services.clone();
    cx.on_app_quit(move |_| {
        let runtime = services.runtime.clone();
        let receive = services.receive.clone();
        async move {
            runtime.stop();
            receive.stop();
        }
    })
    .detach();
}

pub(crate) fn menu_state(
    ps5_configured: bool,
    running: bool,
    snapshot: &TelemetryUiState,
) -> MenuState {
    let pending_capture =
        running && snapshot.capture_state == lapcraft_domain::CaptureState::Capturing;
    let connection = if pending_capture {
        ConnectionMenuState::Capturing
    } else if !running {
        ConnectionMenuState::Disconnected
    } else if snapshot.connected {
        ConnectionMenuState::Connected
    } else {
        ConnectionMenuState::Connecting
    };
    MenuState {
        ps5_configured,
        connection,
        capture_eligible: running && snapshot.connected && snapshot.lap_start_observed,
        pending_capture,
    }
}

pub(crate) fn menu_command(action: MenuAction, ps5_configured: bool) -> ShellCommand {
    match action {
        MenuAction::Connect if !ps5_configured => ShellCommand::OpenWindow,
        MenuAction::Connect => ShellCommand::Connect,
        MenuAction::Disconnect => ShellCommand::Disconnect,
        MenuAction::CaptureLap => ShellCommand::CaptureLap,
        MenuAction::CancelCapture => ShellCommand::CancelCapture,
        MenuAction::OpenWindow => ShellCommand::OpenWindow,
        MenuAction::Quit => ShellCommand::QuitRequested,
    }
}

fn settings_path(paths: &AppPaths) -> PathBuf {
    paths.config_dir.join("settings.json")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SettingsStamp {
    modified: Option<SystemTime>,
    len: u64,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}

fn settings_stamp(path: &Path) -> Option<SettingsStamp> {
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata.modified().ok();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(SettingsStamp {
            modified,
            len: metadata.len(),
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        Some(SettingsStamp {
            modified,
            len: metadata.len(),
        })
    }
}

struct SettingsCache {
    path: PathBuf,
    stamp: Option<SettingsStamp>,
    settings: Settings,
}

impl SettingsCache {
    fn load(path: PathBuf) -> Self {
        let stamp = settings_stamp(&path);
        let settings = Settings::load(&path);
        Self {
            path,
            stamp,
            settings,
        }
    }

    fn refresh(&mut self) -> &Settings {
        let stamp = settings_stamp(&self.path);
        if stamp != self.stamp {
            self.settings = Settings::load(&self.path);
            self.stamp = stamp;
        }
        &self.settings
    }
}

fn with_settings<T>(cache: &Mutex<SettingsCache>, update: impl FnOnce(&Settings) -> T) -> T {
    let mut cache = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    update(cache.refresh())
}

fn capture_config(services: &AppServices, settings: &Settings) -> Option<CaptureConfig> {
    let owner = DriverProfileStore::new(&services.paths.config_dir)
        .load()
        .owner()
        .map(|profile| profile.psn_id);
    capture_config_from_settings(
        settings,
        &services.paths.data_dir,
        services.catalog.clone(),
        owner,
    )
}

fn take_pending_notice(slot: &Mutex<Option<PendingNotice>>) -> Option<PendingNotice> {
    slot.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

fn store_pending_notice(slot: &Mutex<Option<PendingNotice>>, notice: PendingNotice) {
    *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(notice);
}

fn take_pending_files(slot: &Mutex<Vec<PathBuf>>) -> Vec<PathBuf> {
    std::mem::take(&mut *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

fn store_pending_files(slot: &Mutex<Vec<PathBuf>>, paths: Vec<PathBuf>) {
    slot.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .extend(paths);
}

pub(crate) struct Shell {
    services: Arc<AppServices>,
    instance: Option<Box<dyn InstanceSource>>,
    os: ShellOs,
    _lock: Option<SingleInstance>,
    last_status: Option<MenuState>,
    pending_notice: Arc<Mutex<Option<PendingNotice>>>,
    pending_warning: Arc<Mutex<Option<QuitWarningKind>>>,
    pending_files: Arc<Mutex<Vec<PathBuf>>>,
    pending_clips: Arc<Mutex<Vec<PathBuf>>>,
    pending_urls: Arc<Mutex<Vec<String>>>,
    settings: Arc<Mutex<SettingsCache>>,
}

impl Shell {
    pub(crate) fn new(
        services: Arc<AppServices>,
        instance: Option<Box<dyn InstanceSource>>,
        os: ShellOs,
        lock: Option<SingleInstance>,
    ) -> Self {
        let pending_notice = Arc::new(Mutex::new(None));
        let handler_pending_notice = pending_notice.clone();
        let settings = Arc::new(Mutex::new(SettingsCache::load(settings_path(
            &services.paths,
        ))));
        let receive_settings = Settings::load(&settings_path(&services.paths));
        sync_receive(
            &services.receive,
            &receive_settings,
            &services.paths.data_dir,
            services.secrets.as_ref(),
        );
        let handler_settings = settings.clone();
        let sender = services.commands.clone();
        services.status.set_handler(Arc::new(move |action| {
            let configured = with_settings(&handler_settings, ps5_configured);
            if action == MenuAction::Connect && !configured {
                store_pending_notice(
                    &handler_pending_notice,
                    (PS5_ADDRESS_NOTICE.to_owned(), NoticeKind::Error),
                );
            }
            let _ = sender.send(menu_command(action, configured));
        }));
        Self {
            services,
            instance,
            os,
            _lock: lock,
            last_status: None,
            pending_notice,
            pending_warning: Arc::new(Mutex::new(None)),
            pending_files: Arc::new(Mutex::new(Vec::new())),
            pending_clips: Arc::new(Mutex::new(Vec::new())),
            pending_urls: Arc::new(Mutex::new(Vec::new())),
            settings,
        }
    }

    pub(crate) fn open_window(&self, cx: &mut App) {
        let services = self.services.clone();
        let hook_services = self.services.clone();
        let os = self.os;
        let pending_notice = take_pending_notice(&self.pending_notice);
        let pending_warning = self
            .pending_warning
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        let pending_files = take_pending_files(&self.pending_files);
        let pending_clips = std::mem::take(
            &mut *self
                .pending_clips
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        let pending_urls = std::mem::take(
            &mut *self
                .pending_urls
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        let build = BuildInfo::current();
        let task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1080.), px(700.))),
                icon: window_icon(),
                titlebar: Some(TitlebarOptions {
                    title: Some(build.app_name.into()),
                    ..Default::default()
                }),
                app_id: Some(build.app_id.to_owned()),
                ..Default::default()
            },
            move |window, cx| {
                window.on_window_should_close(cx, move |_window, cx| {
                    let last_window = cx.windows().len() <= 1;
                    let capture_active = capture_active(&hook_services.runtime);
                    match close_decision(os, last_window, capture_active) {
                        CloseDecision::Allow => true,
                        CloseDecision::Warn => {
                            let _ = hook_services.commands.send(ShellCommand::CloseRequested);
                            false
                        }
                    }
                });
                cx.new(|cx| AppState::new_with_services(services, window, cx))
            },
        );
        cx.spawn(async move |cx| {
            if let Ok(handle) = task.await {
                let _ = handle.update(cx, |app, window, cx| {
                    window.activate_window();
                    let has_updates = pending_notice.is_some()
                        || pending_warning.is_some()
                        || !pending_files.is_empty()
                        || !pending_clips.is_empty()
                        || !pending_urls.is_empty();
                    if let Some((text, kind)) = pending_notice {
                        app.set_notice(text, kind);
                    }
                    if !pending_files.is_empty() {
                        app.open_paths(&pending_files, window, cx);
                    }
                    for path in pending_clips {
                        app.receive_phone_clip(path, window, cx);
                    }
                    for url in pending_urls {
                        app.handle_external_url(&url, window, cx);
                    }
                    if let Some(kind) = pending_warning {
                        app.open_quit_warning(kind, window, cx);
                    }
                    if has_updates {
                        cx.notify();
                    }
                });
                cx.update(|cx| cx.activate(true));
            }
        })
        .detach();
        cx.activate(true);
    }

    pub(crate) fn focus_or_open(&self, cx: &mut App) {
        if let Some(handle) = cx.windows().last().copied() {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
            cx.activate(true);
            return;
        }
        self.open_window(cx);
    }

    pub(crate) fn forward_instance_commands(&self) {
        let Some(instance) = self.instance.as_ref() else {
            return;
        };
        while let Some(command) = instance.try_recv() {
            let command = match command {
                InstanceCommand::OpenFiles(paths) => ShellCommand::OpenFiles(paths),
                InstanceCommand::Focus => ShellCommand::FocusWindow,
            };
            let _ = self.services.commands.send(command);
        }
    }

    pub(crate) fn poll(&mut self, cx: &mut App) {
        self.forward_instance_commands();
        while let Some(command) = self.services.try_recv_command() {
            self.handle_command(command, cx);
        }
        self.deliver_received_clips(cx);
        self.update_status(cx);
    }

    fn deliver_received_clips(&mut self, cx: &mut App) {
        let paths: Vec<PathBuf> = self
            .services
            .receive
            .take_events()
            .into_iter()
            .map(|event| match event {
                ReceiveEvent::ClipReceived { path } => path,
            })
            .collect();
        for path in paths {
            self.deliver_received_clip(path, cx);
        }
    }

    fn deliver_received_clip(&mut self, path: PathBuf, cx: &mut App) {
        if let Some(handle) = cx
            .windows()
            .into_iter()
            .rev()
            .find_map(|handle| handle.downcast::<AppState>())
        {
            let _ = handle.update(cx, |app, window, cx| {
                app.receive_phone_clip(path, window, cx);
                window.activate_window();
            });
            cx.activate(true);
            return;
        }
        self.pending_clips
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(path);
        self.open_window(cx);
    }

    fn handle_command(&mut self, command: ShellCommand, cx: &mut App) {
        match command {
            ShellCommand::OpenWindow | ShellCommand::FocusWindow => self.focus_or_open(cx),
            ShellCommand::OpenFiles(paths) => self.open_files(paths, cx),
            ShellCommand::OpenUrl(url) => self.open_url(url, cx),
            ShellCommand::QuitRequested => self.request_quit(cx),
            ShellCommand::CloseRequested => self.request_close(cx),
            ShellCommand::Connect => self.connect(cx),
            ShellCommand::Disconnect => self.disconnect(cx),
            ShellCommand::CaptureLap => self.capture_lap(cx),
            ShellCommand::CancelCapture => self.cancel_capture(cx),
            ShellCommand::Relaunch(command) => self.relaunch(command, cx),
        }
    }

    fn relaunch(&mut self, command: RelaunchCommand, cx: &mut App) {
        let build = BuildInfo::current();
        let owns_bridge = self
            .instance
            .as_deref()
            .is_some_and(InstanceSource::owns_bridge);
        let _ = self.instance.take();
        let _ = self._lock.take();
        match command.spawn() {
            Ok(_) => cx.quit(),
            Err(error) => {
                let mut failures =
                    vec![format!("Could not relaunch LapCraft after update: {error}")];
                match SingleInstance::acquire(&self.services.paths.cache_dir, build.app_id) {
                    Ok(lock) => self._lock = Some(lock),
                    Err(lock_error) => failures.push(format!(
                        "could not reacquire the single-instance lock: {lock_error}"
                    )),
                }
                if owns_bridge {
                    match InstanceBridge::bind(instance_bridge_path(&self.services.paths)) {
                        Ok(bridge) => self.instance = Some(Box::new(bridge)),
                        Err(bridge_error) => failures.push(format!(
                            "could not restore the instance bridge: {bridge_error}"
                        )),
                    }
                }
                self.queue_notice(failures.join("; "), NoticeKind::Error);
                self.flush_pending_notice(cx);
            }
        }
    }

    fn open_files(&mut self, paths: Vec<PathBuf>, cx: &mut App) {
        if paths.is_empty() {
            self.focus_or_open(cx);
            return;
        }
        if let Some(handle) = cx
            .windows()
            .into_iter()
            .rev()
            .find_map(|handle| handle.downcast::<AppState>())
        {
            let _ = handle.update(cx, |app, window, cx| {
                app.open_paths(&paths, window, cx);
                window.activate_window();
            });
            cx.activate(true);
            return;
        }
        store_pending_files(&self.pending_files, paths);
        self.open_window(cx);
    }

    fn open_url(&mut self, url: String, cx: &mut App) {
        if let Some(handle) = cx
            .windows()
            .into_iter()
            .rev()
            .find_map(|handle| handle.downcast::<AppState>())
        {
            let _ = handle.update(cx, |app, window, cx| {
                app.handle_external_url(&url, window, cx);
                window.activate_window();
            });
            cx.activate(true);
            return;
        }
        self.pending_urls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(url);
        self.open_window(cx);
    }

    fn request_quit(&mut self, cx: &mut App) {
        if capture_active(&self.services.runtime) {
            self.show_warning(QuitWarningKind::Quit, cx);
            return;
        }
        self.services.runtime.stop();
        cx.quit();
    }

    fn request_close(&mut self, cx: &mut App) {
        if !capture_active(&self.services.runtime) {
            self.close_last_window(cx);
            return;
        }
        self.show_warning(QuitWarningKind::CloseWindow, cx);
    }

    fn show_warning(&self, kind: QuitWarningKind, cx: &mut App) {
        if let Some(handle) = cx
            .windows()
            .into_iter()
            .rev()
            .find_map(|handle| handle.downcast::<AppState>())
        {
            let _ = handle.update(cx, |app, window, cx| {
                app.open_quit_warning(kind, window, cx);
                window.activate_window();
            });
            cx.activate(true);
            return;
        }
        *self
            .pending_warning
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(kind);
        self.open_window(cx);
    }

    fn close_last_window(&self, cx: &mut App) {
        if let Some(handle) = cx
            .windows()
            .into_iter()
            .rev()
            .find_map(|handle| handle.downcast::<AppState>())
        {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn queue_notice(&self, text: impl Into<String>, kind: NoticeKind) {
        store_pending_notice(&self.pending_notice, (text.into(), kind));
    }

    fn flush_pending_notice(&self, cx: &mut App) {
        let Some((text, kind)) = take_pending_notice(&self.pending_notice) else {
            return;
        };
        let mut shown = false;
        for window in cx.windows() {
            let Ok(entity) = window.read::<AppState, _, _>(&*cx, |entity, _| entity) else {
                continue;
            };
            entity.update(cx, |app, cx| {
                app.set_notice(text.clone(), kind);
                cx.notify();
            });
            shown = true;
        }
        if !shown {
            store_pending_notice(&self.pending_notice, (text, kind));
        }
    }

    fn connect(&mut self, cx: &mut App) {
        let prepared = with_settings(&self.settings, |settings| {
            capture_config(&self.services, settings).map(|config| (settings.ps5_ip.clone(), config))
        });
        let Some((ps5_ip, config)) = prepared else {
            self.queue_notice(PS5_ADDRESS_NOTICE, NoticeKind::Error);
            self.open_window(cx);
            return;
        };
        match self.services.runtime.start(config) {
            Ok(()) => self.queue_notice(
                format!("Listening for GT7 telemetry from {ps5_ip}"),
                NoticeKind::Info,
            ),
            Err(error) => self.queue_notice(error, NoticeKind::Error),
        }
        self.flush_pending_notice(cx);
    }

    fn disconnect(&mut self, cx: &mut App) {
        self.services.runtime.stop();
        self.queue_notice("Disconnected from PS5", NoticeKind::Info);
        self.flush_pending_notice(cx);
    }

    fn capture_lap(&mut self, cx: &mut App) {
        if let Err(error) = self.services.runtime.request_capture() {
            self.queue_notice(error, NoticeKind::Error);
            self.flush_pending_notice(cx);
        }
    }

    fn cancel_capture(&mut self, cx: &mut App) {
        match self.services.runtime.cancel_capture() {
            Ok(()) => self.queue_notice("Capture cancelled", NoticeKind::Info),
            Err(error) => self.queue_notice(error, NoticeKind::Error),
        }
        self.flush_pending_notice(cx);
    }

    fn update_status(&mut self, cx: &mut App) {
        self.services.runtime.refresh_state();
        let running = self.services.runtime.is_running();
        let snapshot = self.services.runtime.snapshot();
        let configured = with_settings(&self.settings, ps5_configured);
        let state = menu_state(configured, running, &snapshot);
        if self.last_status.as_ref() != Some(&state) {
            self.services.status.update(&state);
            self.last_status = Some(state);
        }
        self.flush_pending_notice(cx);
    }

    pub(crate) fn spawn_command_loop(mut self, cx: &mut App) -> Task<()> {
        let executor = cx.background_executor().clone();
        cx.spawn(async move |cx| {
            loop {
                executor.timer(POLL_INTERVAL).await;
                cx.update(|cx| self.poll(cx));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::bind_keys;
    use gpui::{AnyWindowHandle, TestAppContext, VisualTestContext};
    use lapcraft_app::secrets::MemorySecretStore;
    use lapcraft_app::{
        CaptureConfig, CaptureEvent, CaptureHandle, ReceiveConfig, TelemetryUiState,
    };
    use lapcraft_formats::LapRecord;
    use lapcraft_platform::{InstanceError, StatusHandler};
    use lapcraft_storage::LapStore;
    use std::collections::VecDeque;
    use std::fs;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_paths(name: &str) -> AppPaths {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = if cfg!(unix) {
            std::path::PathBuf::from("/tmp").join(format!("lc-{}-{id}", std::process::id()))
        } else {
            std::env::temp_dir().join(format!("lapcraft-shell-{name}-{}-{id}", std::process::id()))
        };
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        AppPaths {
            data_dir: root.join("data"),
            config_dir: root.join("config"),
            cache_dir: root.join("cache"),
        }
    }

    #[test]
    fn startup_recovery_restores_interrupted_swap_and_cleans_partials_before_app_use() {
        let paths = temp_paths("startup-recovery");
        let installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        let backup = installed.with_file_name("LapCraft-Preview-x86_64.AppImage.update-backup");
        let staged = installed.with_file_name("LapCraft-Preview-x86_64.AppImage.update-new");
        fs::write(&backup, b"old-binary").unwrap();
        fs::write(&staged, b"partial-new").unwrap();
        let expected_staging = paths.data_dir.join("updates");
        fs::create_dir_all(&expected_staging).unwrap();
        let partial = expected_staging.join("LapCraft-Preview.AppImage.123.0.partial");
        let unpacked = expected_staging.join("LapCraft-Preview.AppImage");
        fs::write(&partial, b"abandoned").unwrap();
        fs::write(&unpacked, b"verified-download").unwrap();
        recover_update_on_startup(&paths, |staging_root| {
            assert_eq!(staging_root, expected_staging);
            Ok(InstallPlan::LinuxAppImage {
                installed_path: installed.clone(),
            })
        })
        .unwrap();
        assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
        assert!(!backup.exists());
        assert!(!staged.exists());
        assert!(!partial.exists());
        assert_eq!(fs::read(&unpacked).unwrap(), b"verified-download");
    }

    #[derive(Default)]
    struct RecordingStatus {
        updates: AtomicUsize,
        states: Mutex<Vec<MenuState>>,
        handler: Mutex<Option<StatusHandler>>,
    }

    impl RecordingStatus {
        fn updates(&self) -> usize {
            self.updates.load(Ordering::SeqCst)
        }

        fn states(&self) -> Vec<MenuState> {
            self.states.lock().unwrap().clone()
        }

        fn trigger(&self, action: MenuAction) {
            let handler = self
                .handler
                .lock()
                .unwrap()
                .clone()
                .expect("status handler is installed");
            handler(action);
        }
    }

    impl StatusItem for RecordingStatus {
        fn update(&self, state: &MenuState) {
            self.states.lock().unwrap().push(*state);
            self.updates.fetch_add(1, Ordering::SeqCst);
        }

        fn set_handler(&self, handler: StatusHandler) {
            *self.handler.lock().unwrap() = Some(handler);
        }
    }

    #[derive(Clone, Default)]
    struct FakeInstance {
        queue: Arc<Mutex<VecDeque<InstanceCommand>>>,
    }

    impl FakeInstance {
        fn push(&self, command: InstanceCommand) {
            self.queue.lock().unwrap().push_back(command);
        }
    }

    impl InstanceSource for FakeInstance {
        fn try_recv(&self) -> Option<InstanceCommand> {
            self.queue.lock().unwrap().pop_front()
        }
    }

    fn start_detached_runtime(
        paths: &AppPaths,
    ) -> (Arc<CaptureRuntime>, mpsc::Sender<CaptureEvent>) {
        let runtime = Arc::new(CaptureRuntime::new());
        let (sender, receiver) = mpsc::channel();
        let config = CaptureConfig::new(
            "127.0.0.1".parse().unwrap(),
            &paths.data_dir,
            Arc::new(Catalog::new()),
        );
        runtime
            .start_with(config, |_| Ok(CaptureHandle::detached(receiver)))
            .unwrap();
        (runtime, sender)
    }

    fn mark_runtime_connected(runtime: &CaptureRuntime, sender: &mpsc::Sender<CaptureEvent>) {
        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: true,
                ..Default::default()
            }))
            .unwrap();
        runtime.poll_events();
        assert!(runtime.snapshot().connected);
    }

    fn quit_warning_for(app: &TestAppContext, handle: AnyWindowHandle) -> Option<QuitWarningKind> {
        handle
            .read::<AppState, _, _>(app, |state, app| state.read(app).quit_warning())
            .unwrap()
    }

    fn open_shell_window(
        services: Arc<AppServices>,
        os: ShellOs,
    ) -> (TestAppContext, Shell, AnyWindowHandle) {
        let shell = Shell::new(services, None, os, None);
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| shell.open_window(cx));
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);
        (app, shell, handle)
    }

    fn services_with(
        paths: AppPaths,
        runtime: Arc<CaptureRuntime>,
        status: Arc<dyn StatusItem>,
    ) -> Arc<AppServices> {
        Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            runtime,
            ActivationConfig::noop(),
            status,
        ))
    }

    #[test]
    fn closing_window_keeps_capture_runtime_and_status_alive() {
        let paths = temp_paths("close-lifetime");
        let runtime = Arc::new(CaptureRuntime::new());
        let (_sender, receiver) = mpsc::channel();
        let config = CaptureConfig::new(
            "127.0.0.1".parse().unwrap(),
            &paths.data_dir,
            Arc::new(Catalog::new()),
        );
        runtime
            .start_with(config, |_| Ok(CaptureHandle::detached(receiver)))
            .unwrap();
        let status = Arc::new(RecordingStatus::default());
        let weak_status = Arc::downgrade(&status);
        let services = services_with(paths, runtime.clone(), status);
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(|cx| shell.open_window(cx));
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
        assert!(runtime.is_running());

        let handle = app.update(|cx| cx.windows()[0]);
        app.update(|cx| {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
        });
        app.run_until_parked();

        assert_eq!(app.update(|cx| cx.windows().len()), 0);
        assert!(runtime.is_running());
        assert!(weak_status.upgrade().is_some());
    }

    #[test]
    fn open_window_command_reuses_existing_window_and_focuses_it() {
        let paths = temp_paths("open-window");
        let store = LapStore::new(&paths.data_dir);
        let mut record = LapRecord::new("2026-11-22T10:00:00Z", 90_000);
        record.track_label = "Suzuka Circuit".to_owned();
        store.save("lap-shell", &record).unwrap();
        let runtime = Arc::new(CaptureRuntime::new());
        let status = Arc::new(RecordingStatus::default());
        let services = services_with(paths, runtime.clone(), status);
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| {
            shell.open_window(cx);
            shell.spawn_command_loop(cx).detach();
        });
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
        let handle = app.update(|cx| cx.windows()[0]);
        let (window_runtime, library_ids) = handle
            .read::<AppState, _, _>(&app, |state, app| {
                let state = state.read(app);
                (state.capture_runtime(), state.library_ids())
            })
            .unwrap();
        assert!(Arc::ptr_eq(&window_runtime, &runtime));
        assert_eq!(library_ids, vec!["lap-shell".to_owned()]);
        {
            let mut visual = VisualTestContext::from_window(handle, &app);
            visual.deactivate_window();
        }
        assert_eq!(app.update(|cx| cx.active_window()), None);

        services.commands.send(ShellCommand::OpenWindow).unwrap();
        app.executor().advance_clock(POLL_INTERVAL);
        app.run_until_parked();

        assert_eq!(app.update(|cx| cx.windows()), vec![handle]);
        assert_eq!(app.update(|cx| cx.active_window()), Some(handle));

        app.update(|cx| {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
        });
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 0);
        services.commands.send(ShellCommand::OpenWindow).unwrap();
        app.executor().advance_clock(POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
    }

    #[test]
    fn focus_window_command_reuses_existing_window() {
        let paths = temp_paths("focus-window");
        let runtime = Arc::new(CaptureRuntime::new());
        let services = services_with(paths, runtime, Arc::new(RecordingStatus::default()));
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(|cx| {
            shell.spawn_command_loop(cx).detach();
        });
        services.commands.send(ShellCommand::FocusWindow).unwrap();
        app.executor().advance_clock(POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
        let handle = app.update(|cx| cx.windows()[0]);
        {
            let mut visual = VisualTestContext::from_window(handle, &app);
            visual.deactivate_window();
        }
        assert_eq!(app.update(|cx| cx.active_window()), None);

        services.commands.send(ShellCommand::FocusWindow).unwrap();
        app.executor().advance_clock(POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows()), vec![handle]);
        assert_eq!(app.update(|cx| cx.active_window()), Some(handle));
    }

    #[test]
    fn menu_open_lapcraft_focuses_existing_window() {
        let paths = temp_paths("menu-open-lapcraft");
        let runtime = Arc::new(CaptureRuntime::new());
        let status = Arc::new(RecordingStatus::default());
        let services = services_with(paths, runtime, status.clone());
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(|cx| {
            shell.open_window(cx);
            shell.spawn_command_loop(cx).detach();
        });
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);
        {
            let mut visual = VisualTestContext::from_window(handle, &app);
            visual.deactivate_window();
        }
        status.trigger(MenuAction::OpenWindow);
        app.executor().advance_clock(POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows()), vec![handle]);
        assert_eq!(app.update(|cx| cx.active_window()), Some(handle));
    }

    #[test]
    fn second_instance_open_files_delivers_to_command_channel() {
        let paths = temp_paths("instance-open-files");
        let runtime = Arc::new(CaptureRuntime::new());
        let services = services_with(paths, runtime, Arc::new(RecordingStatus::default()));
        let instance = FakeInstance::default();
        let files = vec![PathBuf::from("/tmp/lapcraft-import.zip")];
        instance.push(InstanceCommand::OpenFiles(files.clone()));
        let shell = Shell::new(
            services.clone(),
            Some(Box::new(instance.clone())),
            ShellOs::Linux,
            None,
        );
        shell.forward_instance_commands();
        assert_eq!(
            services.try_recv_command(),
            Some(ShellCommand::OpenFiles(files))
        );

        instance.push(InstanceCommand::Focus);
        shell.forward_instance_commands();
        assert_eq!(services.try_recv_command(), Some(ShellCommand::FocusWindow));
    }

    #[test]
    fn linux_close_policy_allows_quit_when_disconnected() {
        let paths = temp_paths("close-disconnected");
        let (runtime, _sender) = start_detached_runtime(&paths);
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(|cx| shell.open_window(cx));
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);
        let mut cx = VisualTestContext::from_window(handle, &app);
        assert!(cx.simulate_close());
        assert_eq!(
            close_decision(ShellOs::Linux, true, false),
            CloseDecision::Allow
        );
        assert_eq!(services.try_recv_command(), None);
        assert!(runtime.is_running());
    }

    #[test]
    fn linux_close_policy_routes_warning_when_connected() {
        let paths = temp_paths("close-connected");
        let (runtime, sender) = start_detached_runtime(&paths);
        mark_runtime_connected(&runtime, &sender);
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(|cx| shell.open_window(cx));
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);
        let mut cx = VisualTestContext::from_window(handle, &app);
        assert!(!cx.simulate_close());
        assert_eq!(
            services.try_recv_command(),
            Some(ShellCommand::CloseRequested)
        );
        assert_eq!(
            close_decision(ShellOs::Linux, true, true),
            CloseDecision::Warn
        );
        assert_eq!(
            close_decision(ShellOs::Linux, false, true),
            CloseDecision::Allow
        );
        assert_eq!(
            close_decision(ShellOs::MacOs, true, true),
            CloseDecision::Allow
        );
        assert!(runtime.is_running());
    }

    #[test]
    fn quit_warning_cancel_and_confirm_with_pending_capture() {
        let paths = temp_paths("quit-warning-pending");
        let (runtime, sender) = start_detached_runtime(&paths);
        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: true,
                capture_state: lapcraft_domain::CaptureState::Capturing,
                ..Default::default()
            }))
            .unwrap();
        runtime.refresh_state();
        sender
            .send(CaptureEvent::LapSaved {
                lap_id: "lap-quit-cancel".to_owned(),
                lap_time_ms: 90_000,
            })
            .unwrap();
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let (app, mut shell, handle) = open_shell_window(services.clone(), ShellOs::MacOs);

        services.commands.send(ShellCommand::QuitRequested).unwrap();
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(quit_warning_for(&app, handle), Some(QuitWarningKind::Quit));
        assert!(runtime.is_running());
        assert!(runtime.snapshot().connected);
        assert_eq!(
            runtime.snapshot().capture_state,
            lapcraft_domain::CaptureState::Capturing
        );

        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            cx.simulate_keystrokes("escape");
        }
        assert_eq!(quit_warning_for(&app, handle), None);
        assert!(runtime.is_running());
        assert!(runtime.snapshot().connected);
        assert_eq!(
            runtime.snapshot().capture_state,
            lapcraft_domain::CaptureState::Capturing
        );
        let events = runtime.poll_events();
        assert!(events.iter().any(|event| matches!(
            event,
            CaptureEvent::LapSaved { lap_id, lap_time_ms }
                if lap_id == "lap-quit-cancel" && *lap_time_ms == 90_000
        )));

        services.commands.send(ShellCommand::QuitRequested).unwrap();
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(quit_warning_for(&app, handle), Some(QuitWarningKind::Quit));
        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            cx.simulate_keystrokes("enter");
        }
        assert_eq!(quit_warning_for(&app, handle), None);
        assert!(!runtime.is_running());
        assert!(!runtime.snapshot().connected);
        assert_eq!(
            runtime.snapshot().capture_state,
            lapcraft_domain::CaptureState::Idle
        );
    }

    #[test]
    fn quit_request_disconnected_skips_warning() {
        let paths = temp_paths("quit-disconnected");
        let (runtime, _sender) = start_detached_runtime(&paths);
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let (app, mut shell, handle) = open_shell_window(services.clone(), ShellOs::MacOs);
        services.commands.send(ShellCommand::QuitRequested).unwrap();
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(quit_warning_for(&app, handle), None);
        assert!(!runtime.is_running());
    }

    #[test]
    fn quit_request_pending_capture_warns_without_connection() {
        let paths = temp_paths("quit-pending-only");
        let (runtime, sender) = start_detached_runtime(&paths);
        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: false,
                capture_state: lapcraft_domain::CaptureState::Capturing,
                ..Default::default()
            }))
            .unwrap();
        runtime.refresh_state();
        assert!(capture_active(&runtime));
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let (app, mut shell, handle) = open_shell_window(services.clone(), ShellOs::MacOs);
        services.commands.send(ShellCommand::QuitRequested).unwrap();
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(quit_warning_for(&app, handle), Some(QuitWarningKind::Quit));
        assert!(runtime.is_running());
    }

    #[test]
    fn close_warning_cancel_preserves_capture_and_confirm_closes() {
        let paths = temp_paths("close-warning-linux");
        let (runtime, sender) = start_detached_runtime(&paths);
        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: true,
                capture_state: lapcraft_domain::CaptureState::Capturing,
                ..Default::default()
            }))
            .unwrap();
        runtime.refresh_state();
        sender
            .send(CaptureEvent::LapSaved {
                lap_id: "lap-close-cancel".to_owned(),
                lap_time_ms: 90_000,
            })
            .unwrap();
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let (app, mut shell, handle) = open_shell_window(services.clone(), ShellOs::Linux);
        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            assert!(!cx.simulate_close());
        }
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(
            quit_warning_for(&app, handle),
            Some(QuitWarningKind::CloseWindow)
        );
        assert!(runtime.is_running());
        assert!(runtime.snapshot().connected);

        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            cx.simulate_keystrokes("escape");
        }
        assert_eq!(quit_warning_for(&app, handle), None);
        assert!(runtime.is_running());
        assert!(runtime.snapshot().connected);
        assert_eq!(
            runtime.snapshot().capture_state,
            lapcraft_domain::CaptureState::Capturing
        );
        let events = runtime.poll_events();
        assert!(events.iter().any(|event| matches!(
            event,
            CaptureEvent::LapSaved { lap_id, lap_time_ms }
                if lap_id == "lap-close-cancel" && *lap_time_ms == 90_000
        )));

        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            assert!(!cx.simulate_close());
        }
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(
            quit_warning_for(&app, handle),
            Some(QuitWarningKind::CloseWindow)
        );
        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            cx.simulate_keystrokes("enter");
        }
        assert!(!runtime.is_running());
        assert!(!runtime.snapshot().connected);
        assert_eq!(
            runtime.snapshot().capture_state,
            lapcraft_domain::CaptureState::Idle
        );
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 0);
    }

    #[test]
    fn close_warning_pending_capture_warns_on_linux() {
        let paths = temp_paths("close-pending-linux");
        let (runtime, sender) = start_detached_runtime(&paths);
        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: false,
                capture_state: lapcraft_domain::CaptureState::Capturing,
                ..Default::default()
            }))
            .unwrap();
        runtime.refresh_state();
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let (app, mut shell, handle) = open_shell_window(services.clone(), ShellOs::Linux);
        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            assert!(!cx.simulate_close());
        }
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(
            quit_warning_for(&app, handle),
            Some(QuitWarningKind::CloseWindow)
        );
        assert!(runtime.is_running());
    }

    #[test]
    fn linux_close_disconnected_skips_warning() {
        let paths = temp_paths("close-disconnected-warning");
        let (runtime, _sender) = start_detached_runtime(&paths);
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let (app, mut shell, handle) = open_shell_window(services.clone(), ShellOs::Linux);
        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            assert!(cx.simulate_close());
        }
        assert_eq!(services.try_recv_command(), None);
        assert_eq!(quit_warning_for(&app, handle), None);
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert_eq!(quit_warning_for(&app, handle), None);
        assert!(runtime.is_running());
    }

    #[test]
    fn macos_close_never_warns_or_quits_during_capture() {
        let paths = temp_paths("close-macos-connected");
        let (runtime, sender) = start_detached_runtime(&paths);
        mark_runtime_connected(&runtime, &sender);
        let status = Arc::new(RecordingStatus::default());
        let weak_status = Arc::downgrade(&status);
        let services = services_with(paths, runtime.clone(), status);
        let (app, shell, handle) = open_shell_window(services.clone(), ShellOs::MacOs);
        let _shell = shell;
        {
            let mut cx = VisualTestContext::from_window(handle, &app);
            assert!(cx.simulate_close());
        }
        assert_eq!(services.try_recv_command(), None);
        assert_eq!(quit_warning_for(&app, handle), None);
        assert!(runtime.is_running());
        assert!(runtime.snapshot().connected);
        app.update(|cx| {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
        });
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 0);
        assert!(runtime.is_running());
        assert!(runtime.snapshot().connected);
        assert!(weak_status.upgrade().is_some());
    }

    #[test]
    fn status_item_receives_runtime_state_updates_and_routes_open_window() {
        let paths = temp_paths("status-update");
        let runtime = Arc::new(CaptureRuntime::new());
        let status = Arc::new(RecordingStatus::default());
        let services = services_with(paths, runtime, status.clone());
        let mut shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(|cx| shell.poll(cx));
        assert_eq!(status.updates(), 1);
        status.trigger(MenuAction::OpenWindow);
        assert_eq!(services.try_recv_command(), Some(ShellCommand::OpenWindow));
        status.trigger(MenuAction::Quit);
        assert_eq!(
            services.try_recv_command(),
            Some(ShellCommand::QuitRequested)
        );
    }

    #[test]
    fn menu_state_maps_connection_states_and_capture_flags() {
        let disconnected = menu_state(true, false, &TelemetryUiState::default());
        assert_eq!(disconnected.connection, ConnectionMenuState::Disconnected);
        assert!(disconnected.ps5_configured);
        assert!(!disconnected.capture_eligible);
        assert!(!disconnected.pending_capture);

        let connecting = menu_state(false, true, &TelemetryUiState::default());
        assert_eq!(connecting.connection, ConnectionMenuState::Connecting);
        assert!(!connecting.ps5_configured);

        let connected = menu_state(
            true,
            true,
            &TelemetryUiState {
                connected: true,
                ..Default::default()
            },
        );
        assert_eq!(connected.connection, ConnectionMenuState::Connected);
        assert!(!connected.capture_eligible);

        let eligible = menu_state(
            true,
            true,
            &TelemetryUiState {
                connected: true,
                lap_start_observed: true,
                ..Default::default()
            },
        );
        assert_eq!(eligible.connection, ConnectionMenuState::Connected);
        assert!(eligible.capture_eligible);
        assert!(!eligible.pending_capture);

        let capturing = menu_state(
            true,
            true,
            &TelemetryUiState {
                connected: true,
                lap_start_observed: true,
                capture_state: lapcraft_domain::CaptureState::Capturing,
                ..Default::default()
            },
        );
        assert_eq!(capturing.connection, ConnectionMenuState::Capturing);
        assert!(capturing.pending_capture);
    }

    #[test]
    fn menu_actions_map_to_commands_with_missing_address_fallback() {
        assert_eq!(
            menu_command(MenuAction::Connect, true),
            ShellCommand::Connect
        );
        assert_eq!(
            menu_command(MenuAction::Connect, false),
            ShellCommand::OpenWindow
        );
        assert_eq!(
            menu_command(MenuAction::Disconnect, true),
            ShellCommand::Disconnect
        );
        assert_eq!(
            menu_command(MenuAction::CaptureLap, true),
            ShellCommand::CaptureLap
        );
        assert_eq!(
            menu_command(MenuAction::CancelCapture, true),
            ShellCommand::CancelCapture
        );
        assert_eq!(
            menu_command(MenuAction::OpenWindow, true),
            ShellCommand::OpenWindow
        );
        assert_eq!(
            menu_command(MenuAction::Quit, true),
            ShellCommand::QuitRequested
        );
    }

    #[test]
    fn fake_status_records_state_changes_and_enqueues_menu_commands() {
        let paths = temp_paths("status-menu");
        Settings {
            ps5_ip: "192.168.1.50".to_owned(),
            ..Default::default()
        }
        .save(&settings_path(&paths))
        .unwrap();
        let (runtime, sender) = start_detached_runtime(&paths);
        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: true,
                lap_start_observed: true,
                ..Default::default()
            }))
            .unwrap();
        runtime.poll_events();
        let status = Arc::new(RecordingStatus::default());
        let services = services_with(paths.clone(), runtime.clone(), status.clone());
        let mut shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();

        app.update(|cx| shell.poll(cx));
        assert_eq!(status.updates(), 1);
        let states = status.states();
        assert_eq!(states[0].connection, ConnectionMenuState::Connected);
        assert!(states[0].ps5_configured);
        assert!(states[0].capture_eligible);
        status.trigger(MenuAction::Connect);
        assert_eq!(services.try_recv_command(), Some(ShellCommand::Connect));
        status.trigger(MenuAction::Disconnect);
        assert_eq!(services.try_recv_command(), Some(ShellCommand::Disconnect));
        status.trigger(MenuAction::CaptureLap);
        assert_eq!(services.try_recv_command(), Some(ShellCommand::CaptureLap));

        app.update(|cx| shell.poll(cx));
        assert_eq!(status.updates(), 1);

        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: true,
                lap_start_observed: true,
                capture_state: lapcraft_domain::CaptureState::Capturing,
                ..Default::default()
            }))
            .unwrap();
        runtime.poll_events();
        app.update(|cx| shell.poll(cx));
        assert_eq!(status.updates(), 2);
        let states = status.states();
        assert_eq!(states[1].connection, ConnectionMenuState::Capturing);
        assert!(states[1].pending_capture);
        status.trigger(MenuAction::CancelCapture);
        assert_eq!(
            services.try_recv_command(),
            Some(ShellCommand::CancelCapture)
        );

        Settings {
            ps5_ip: "192.168.1.5x".to_owned(),
            ..Default::default()
        }
        .save(&settings_path(&paths))
        .unwrap();
        app.update(|cx| shell.poll(cx));
        assert_eq!(status.updates(), 3);
        assert!(!status.states()[2].ps5_configured);
        status.trigger(MenuAction::Connect);
        assert_eq!(services.try_recv_command(), Some(ShellCommand::OpenWindow));
    }

    #[test]
    fn status_updates_from_runtime_without_window_and_preserves_lap_events() {
        let paths = temp_paths("status-closed-runtime");
        let (runtime, sender) = start_detached_runtime(&paths);
        let status = Arc::new(RecordingStatus::default());
        let services = services_with(paths, runtime.clone(), status.clone());
        let mut shell = Shell::new(services, None, ShellOs::Linux, None);
        let app = TestAppContext::single();

        sender
            .send(CaptureEvent::State(TelemetryUiState {
                connected: true,
                lap_start_observed: true,
                ..Default::default()
            }))
            .unwrap();
        sender
            .send(CaptureEvent::LapSaved {
                lap_id: "lap-queued".to_owned(),
                lap_time_ms: 90_000,
            })
            .unwrap();
        app.update(|cx| shell.poll(cx));

        assert_eq!(status.updates(), 1);
        let states = status.states();
        assert_eq!(states[0].connection, ConnectionMenuState::Connected);
        assert!(states[0].capture_eligible);
        let events = runtime.poll_events();
        assert!(events.iter().any(|event| matches!(
            event,
            CaptureEvent::LapSaved { lap_id, lap_time_ms }
                if lap_id == "lap-queued" && *lap_time_ms == 90_000
        )));
    }

    #[test]
    fn disconnect_preserves_queued_lap_and_error_events() {
        let paths = temp_paths("disconnect-events");
        let (runtime, sender) = start_detached_runtime(&paths);
        let status = Arc::new(RecordingStatus::default());
        let services = services_with(paths, runtime.clone(), status);
        let mut shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();

        sender
            .send(CaptureEvent::LapSaved {
                lap_id: "lap-before-disconnect".to_owned(),
                lap_time_ms: 90_000,
            })
            .unwrap();
        sender
            .send(CaptureEvent::Error("capture error".to_owned()))
            .unwrap();
        services.commands.send(ShellCommand::Disconnect).unwrap();
        app.update(|cx| shell.poll(cx));

        assert!(!runtime.is_running());
        let events = runtime.poll_events();
        assert!(events.iter().any(|event| matches!(
            event,
            CaptureEvent::LapSaved { lap_id, lap_time_ms }
                if lap_id == "lap-before-disconnect" && *lap_time_ms == 90_000
        )));
        assert!(events.iter().any(
            |event| matches!(event, CaptureEvent::Error(message) if message == "capture error")
        ));
    }

    #[test]
    fn missing_ps5_address_connect_opens_window_with_notice_without_starting_capture() {
        let paths = temp_paths("missing-ps5-connect");
        let runtime = Arc::new(CaptureRuntime::new());
        let status = Arc::new(RecordingStatus::default());
        let services = services_with(paths, runtime.clone(), status.clone());
        let mut shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();

        status.trigger(MenuAction::Connect);
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();

        assert!(!runtime.is_running());
        let handles = app.update(|cx| cx.windows());
        assert_eq!(handles.len(), 1);
        let notice = handles[0]
            .read::<AppState, _, _>(&app, |state, app| {
                state.read(app).notice_text().map(str::to_owned)
            })
            .unwrap();
        assert_eq!(notice.as_deref(), Some(PS5_ADDRESS_NOTICE));

        services.commands.send(ShellCommand::Connect).unwrap();
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();
        assert!(!runtime.is_running());
    }

    #[test]
    fn launch_command_forwards_paths_and_focuses_without_them() {
        assert_eq!(launch_command(Vec::new()), InstanceCommand::Focus);
        let paths = vec![PathBuf::from("/tmp/lap.zip")];
        assert_eq!(
            launch_command(paths.clone()),
            InstanceCommand::OpenFiles(paths)
        );
    }

    #[test]
    fn app_quit_stops_the_shared_runtime() {
        let paths = temp_paths("app-quit");
        let (runtime, _sender) = start_detached_runtime(&paths);
        let services = services_with(paths, runtime.clone(), Arc::new(RecordingStatus::default()));
        let app = TestAppContext::single();
        app.update(|cx| register_app_quit(cx, &services));
        assert!(runtime.is_running());
        app.update(|cx| cx.shutdown());
        assert!(!runtime.is_running());
    }

    #[cfg(unix)]
    #[test]
    fn relaunch_spawn_failure_restores_bridge_and_lock() {
        let paths = temp_paths("relaunch-spawn-failure");
        let build = BuildInfo::current();
        let lock = SingleInstance::acquire(&paths.cache_dir, build.app_id).unwrap();
        let bridge_path = instance_bridge_path(&paths);
        let bridge = InstanceBridge::bind(&bridge_path).unwrap();
        assert!(bridge_path.exists());
        let services = services_with(
            paths.clone(),
            Arc::new(CaptureRuntime::new()),
            Arc::new(RecordingStatus::default()),
        );
        let mut shell = Shell::new(
            services.clone(),
            Some(Box::new(bridge)),
            ShellOs::Linux,
            Some(lock),
        );
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| shell.open_window(cx));
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);

        services
            .commands
            .send(ShellCommand::Relaunch(RelaunchCommand::new(
                "/definitely/missing/lapcraft",
                Vec::<std::ffi::OsString>::new(),
            )))
            .unwrap();
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();

        assert!(bridge_path.exists());
        InstanceBridge::send(&bridge_path, &InstanceCommand::Focus).unwrap();
        assert!(matches!(
            SingleInstance::acquire(&paths.cache_dir, build.app_id),
            Err(InstanceError::AlreadyRunning)
        ));
        let notice = handle
            .read::<AppState, _, _>(&app, |state, app| {
                state.read(app).notice_text().map(str::to_owned)
            })
            .unwrap()
            .expect("relaunch error notice");
        assert!(notice.contains("Could not relaunch LapCraft after update"));
    }

    #[cfg(unix)]
    #[test]
    fn relaunch_spawn_failure_reports_lock_reacquire_failure() {
        let paths = temp_paths("relaunch-lock-failure");
        let build = BuildInfo::current();
        let lock = SingleInstance::acquire(&paths.cache_dir, build.app_id).unwrap();
        let lock_path = paths.cache_dir.join(format!("{}.lock", build.app_id));
        let services = services_with(
            paths.clone(),
            Arc::new(CaptureRuntime::new()),
            Arc::new(RecordingStatus::default()),
        );
        let mut shell = Shell::new(services.clone(), None, ShellOs::Linux, Some(lock));
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| shell.open_window(cx));
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);
        fs::remove_file(&lock_path).unwrap();
        fs::create_dir(&lock_path).unwrap();

        services
            .commands
            .send(ShellCommand::Relaunch(RelaunchCommand::new(
                "/definitely/missing/lapcraft",
                Vec::<std::ffi::OsString>::new(),
            )))
            .unwrap();
        app.update(|cx| shell.poll(cx));
        app.run_until_parked();

        let notice = handle
            .read::<AppState, _, _>(&app, |state, app| {
                state.read(app).notice_text().map(str::to_owned)
            })
            .unwrap()
            .expect("relaunch error notice");
        assert!(notice.contains("Could not relaunch LapCraft after update"));
        assert!(notice.contains("could not reacquire the single-instance lock"));
    }

    #[cfg(unix)]
    #[test]
    fn relaunch_drops_bridge_and_lock_before_spawning() {
        let paths = temp_paths("relaunch-order");
        let build = BuildInfo::current();
        let lock = SingleInstance::acquire(&paths.cache_dir, build.app_id).unwrap();
        let lock_path = paths.cache_dir.join(format!("{}.lock", build.app_id));
        let bridge_path = instance_bridge_path(&paths);
        let bridge = InstanceBridge::bind(&bridge_path).unwrap();
        let marker = paths.cache_dir.join("relaunch-marker");
        let services = services_with(
            paths.clone(),
            Arc::new(CaptureRuntime::new()),
            Arc::new(RecordingStatus::default()),
        );
        let mut shell = Shell::new(
            services.clone(),
            Some(Box::new(bridge)),
            ShellOs::Linux,
            Some(lock),
        );
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| shell.open_window(cx));
        app.run_until_parked();
        let script = format!(
            "test ! -e '{socket}' && {{ ! command -v flock >/dev/null 2>&1 || flock -n '{lock}' true; }} && printf ok > '{marker}'",
            socket = bridge_path.display(),
            lock = lock_path.display(),
            marker = marker.display(),
        );
        services
            .commands
            .send(ShellCommand::Relaunch(RelaunchCommand::new(
                "/bin/sh",
                ["-c", script.as_str()],
            )))
            .unwrap();
        app.update(|cx| shell.poll(cx));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !marker.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "relaunch script did not run"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(fs::read_to_string(&marker).unwrap(), "ok");
        assert!(!bridge_path.exists());
    }

    #[test]
    fn received_phone_clip_opens_window_and_shows_lap_picker() {
        use std::io::{Read as _, Write as _};
        use std::time::{Duration, Instant};

        let paths = temp_paths("phone-receive");
        let store = LapStore::new(&paths.data_dir);
        let record = LapRecord::new("2026-12-20T10:00:00Z", 90_000);
        store.save("lap-phone", &record).unwrap();
        let services = services_with(
            paths.clone(),
            Arc::new(CaptureRuntime::new()),
            Arc::new(RecordingStatus::default()),
        );
        let token = "test-token-1234567890";
        let mut shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        services
            .receive
            .start(ReceiveConfig {
                data_dir: paths.data_dir.clone(),
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                advertised_host: "127.0.0.1".to_owned(),
                token: token.to_owned(),
                max_bytes: 10 * 1024 * 1024,
            })
            .unwrap();
        let port = services.receive.snapshot().port.unwrap();
        let app = TestAppContext::single();
        app.update(bind_keys);
        let clip = fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4"),
        )
        .unwrap();
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!(
            "PUT /receive/{token} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            clip.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(&clip).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        assert!(response.starts_with("HTTP/1.1 200"), "response: {response}");
        let deadline = deadline.max(Instant::now() + Duration::from_secs(5));
        while app.update(|cx| cx.windows().is_empty()) {
            app.update(|cx| shell.poll(cx));
            app.run_until_parked();
            if Instant::now() >= deadline {
                panic!("received clip did not open a window");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);
        let has_prompt = handle
            .read::<AppState, _, _>(&app, |state, app| {
                state.read(app).has_received_clip_prompt()
            })
            .unwrap();
        assert!(has_prompt);
        services.receive.stop();
    }
}
