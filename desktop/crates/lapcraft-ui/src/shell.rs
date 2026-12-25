use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use gpui::{
    App, AppContext as _, Bounds, Task, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use lapcraft_app::secrets::SecretStore;
use lapcraft_app::{CaptureRuntime, Catalog};
use lapcraft_platform::{
    ActivationPolicy, InstanceBridge, InstanceCommand, SingleInstance, SystemActivationPolicy,
};
use lapcraft_storage::AppPaths;

use crate::app::AppState;

pub(crate) const INSTANCE_ID: &str = "io.github.jlai403.lapcraft.preview";
pub(crate) const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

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

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MenuAction {
    OpenWindow,
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MenuState {
    pub(crate) running: bool,
    pub(crate) connected: bool,
}

pub(crate) type StatusHandler = Arc<dyn Fn(MenuAction) + Send + Sync>;

pub(crate) trait StatusItem: Send + Sync {
    fn update(&self, state: &MenuState);
    fn set_handler(&self, handler: StatusHandler);
}

#[derive(Default)]
pub(crate) struct NoopStatusItem;

impl StatusItem for NoopStatusItem {
    fn update(&self, _state: &MenuState) {}

    fn set_handler(&self, _handler: StatusHandler) {}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ShellCommand {
    OpenWindow,
    FocusWindow,
    OpenFiles(Vec<PathBuf>),
    Quit,
    CloseRequested,
}

pub(crate) struct AppServices {
    pub(crate) paths: AppPaths,
    pub(crate) catalog: Arc<Catalog>,
    pub(crate) runtime: Arc<CaptureRuntime>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) activation: ActivationConfig,
    pub(crate) status: Arc<dyn StatusItem>,
    pub(crate) commands: Sender<ShellCommand>,
    pub(crate) command_rx: Mutex<Receiver<ShellCommand>>,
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
        Self {
            paths,
            catalog: Arc::new(Catalog::new()),
            runtime,
            secrets,
            activation,
            status,
            commands,
            command_rx: Mutex::new(command_rx),
        }
    }

    pub(crate) fn system(paths: AppPaths, secrets: Arc<dyn SecretStore>) -> Self {
        Self::new(
            paths,
            secrets,
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::system(),
            Arc::new(NoopStatusItem),
        )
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
}

impl InstanceSource for InstanceBridge {
    fn try_recv(&self) -> Option<InstanceCommand> {
        InstanceBridge::try_recv(self)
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

pub(crate) fn instance_bridge_path(paths: &AppPaths) -> PathBuf {
    paths.cache_dir.join("instance.sock")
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
        async move {
            runtime.stop();
        }
    })
    .detach();
}

pub(crate) struct Shell {
    services: Arc<AppServices>,
    instance: Option<Box<dyn InstanceSource>>,
    os: ShellOs,
    _lock: Option<SingleInstance>,
}

impl Shell {
    pub(crate) fn new(
        services: Arc<AppServices>,
        instance: Option<Box<dyn InstanceSource>>,
        os: ShellOs,
        lock: Option<SingleInstance>,
    ) -> Self {
        let sender = services.commands.clone();
        services.status.set_handler(Arc::new(move |action| {
            let command = match action {
                MenuAction::OpenWindow => ShellCommand::OpenWindow,
                MenuAction::Quit => ShellCommand::Quit,
            };
            let _ = sender.send(command);
        }));
        Self {
            services,
            instance,
            os,
            _lock: lock,
        }
    }

    pub(crate) fn open_window(&self, cx: &mut App) {
        let services = self.services.clone();
        let hook_services = self.services.clone();
        let os = self.os;
        let bounds = Bounds::centered(None, size(px(1180.), px(760.)), cx);
        let task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("LapCraft Preview".into()),
                    ..Default::default()
                }),
                app_id: Some(INSTANCE_ID.to_owned()),
                ..Default::default()
            },
            move |window, cx| {
                window.on_window_should_close(cx, move |_window, cx| {
                    let last_window = cx.windows().len() <= 1;
                    let connected = hook_services.runtime.snapshot().connected;
                    match close_decision(os, last_window, connected) {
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
                let _ = handle.update(cx, |_, window, _| window.activate_window());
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
        self.update_status();
    }

    fn handle_command(&self, command: ShellCommand, cx: &mut App) {
        match command {
            ShellCommand::OpenWindow => self.open_window(cx),
            ShellCommand::FocusWindow => self.focus_or_open(cx),
            ShellCommand::OpenFiles(_paths) => self.focus_or_open(cx),
            ShellCommand::Quit => cx.quit(),
            ShellCommand::CloseRequested => self.focus_or_open(cx),
        }
    }

    fn update_status(&self) {
        let running = self.services.runtime.is_running();
        let connected = running && self.services.runtime.snapshot().connected;
        self.services
            .status
            .update(&MenuState { running, connected });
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
    use gpui::{TestAppContext, VisualTestContext};
    use lapcraft_app::secrets::MemorySecretStore;
    use lapcraft_app::{CaptureConfig, CaptureEvent, CaptureHandle, TelemetryUiState};
    use lapcraft_formats::LapRecord;
    use lapcraft_storage::LapStore;
    use std::collections::VecDeque;
    use std::fs;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_paths(name: &str) -> AppPaths {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("lapcraft-shell-{name}-{}-{id}", std::process::id()));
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

    #[derive(Default)]
    struct RecordingStatus {
        updates: AtomicUsize,
        handler: Mutex<Option<StatusHandler>>,
    }

    impl RecordingStatus {
        fn updates(&self) -> usize {
            self.updates.load(Ordering::SeqCst)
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
        fn update(&self, _state: &MenuState) {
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
    fn open_window_command_opens_new_window_with_same_runtime_and_library() {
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

        services.commands.send(ShellCommand::OpenWindow).unwrap();
        app.executor().advance_clock(POLL_INTERVAL);
        app.run_until_parked();

        let handles = app.update(|cx| cx.windows());
        assert_eq!(handles.len(), 2);
        for handle in handles {
            let (window_runtime, library_ids) = handle
                .read::<AppState, _, _>(&app, |state, app| {
                    let state = state.read(app);
                    (state.capture_runtime(), state.library_ids())
                })
                .unwrap();
            assert!(Arc::ptr_eq(&window_runtime, &runtime));
            assert_eq!(library_ids, vec!["lap-shell".to_owned()]);
        }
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

        services.commands.send(ShellCommand::FocusWindow).unwrap();
        app.executor().advance_clock(POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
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
        assert_eq!(services.try_recv_command(), Some(ShellCommand::Quit));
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
}
