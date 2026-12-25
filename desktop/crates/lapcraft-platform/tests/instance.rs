use lapcraft_platform::{InstanceError, SingleInstance};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lapcraft-platform-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn lock_rejects_second_instance_and_releases_after_drop() {
    let dir = TempDir::new("lock");
    let first = SingleInstance::acquire(&dir.path, "desktop").unwrap();
    assert!(dir.path.join("desktop.lock").is_file());

    let error = SingleInstance::acquire(&dir.path, "desktop").err().unwrap();
    assert!(matches!(error, InstanceError::AlreadyRunning));

    drop(first);
    let second = SingleInstance::acquire(&dir.path, "desktop");
    assert!(second.is_ok());
}

#[test]
fn separate_instance_ids_do_not_conflict() {
    let dir = TempDir::new("lock-ids");
    let _first = SingleInstance::acquire(&dir.path, "desktop").unwrap();
    let second = SingleInstance::acquire(&dir.path, "portable");
    assert!(second.is_ok());
}

#[cfg(unix)]
mod instance_bridge {
    use super::TempDir;
    use lapcraft_platform::{InstanceBridge, InstanceCommand};
    use std::fs;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, Instant};

    fn receive(bridge: &InstanceBridge) -> InstanceCommand {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(command) = bridge.try_recv() {
                return command;
            }
            assert!(Instant::now() < deadline, "no command received");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn bridge_forwards_open_files_and_focus() {
        let dir = TempDir::new("bridge");
        let socket = dir.path.join("instance.sock");
        let bridge = InstanceBridge::bind(&socket).unwrap();

        let files = InstanceCommand::OpenFiles(vec![
            PathBuf::from("/tmp/lapcraft/suzuka.zip"),
            PathBuf::from("/tmp/lapcraft/with space.gran-turismo"),
        ]);
        InstanceBridge::send(&socket, &files).unwrap();
        assert_eq!(receive(&bridge), files);

        InstanceBridge::send(&socket, &InstanceCommand::Focus).unwrap();
        assert_eq!(receive(&bridge), InstanceCommand::Focus);

        drop(bridge);
        assert!(!socket.exists());
    }

    #[test]
    fn bridge_replaces_stale_path_file_and_stale_socket() {
        let dir = TempDir::new("stale");
        let socket = dir.path.join("instance.sock");
        fs::write(&socket, b"stale").unwrap();
        let bridge = InstanceBridge::bind(&socket).unwrap();
        InstanceBridge::send(&socket, &InstanceCommand::Focus).unwrap();
        assert_eq!(receive(&bridge), InstanceCommand::Focus);
        drop(bridge);

        let stale_listener = UnixListener::bind(&socket).unwrap();
        drop(stale_listener);
        assert!(socket.exists());
        let bridge = InstanceBridge::bind(&socket).unwrap();
        InstanceBridge::send(&socket, &InstanceCommand::Focus).unwrap();
        assert_eq!(receive(&bridge), InstanceCommand::Focus);
        drop(bridge);
    }

    #[test]
    fn send_to_missing_bridge_returns_error() {
        let dir = TempDir::new("missing");
        let socket = dir.path.join("missing.sock");
        assert!(InstanceBridge::send(&socket, &InstanceCommand::Focus).is_err());
    }

    #[test]
    fn send_retrying_waits_for_late_bind_and_surfaces_timeout_failure() {
        let dir = TempDir::new("retry");
        let socket = dir.path.join("late.sock");
        let bind_path = socket.clone();
        let binder = thread::spawn(move || {
            thread::sleep(Duration::from_millis(60));
            InstanceBridge::bind(&bind_path).unwrap()
        });
        InstanceBridge::send_retrying(
            &socket,
            &InstanceCommand::Focus,
            Duration::from_millis(500),
            Duration::from_millis(10),
        )
        .unwrap();
        let bridge = binder.join().unwrap();
        assert_eq!(receive(&bridge), InstanceCommand::Focus);

        let missing = dir.path.join("missing.sock");
        let error = InstanceBridge::send_retrying(
            &missing,
            &InstanceCommand::Focus,
            Duration::from_millis(40),
            Duration::from_millis(5),
        )
        .unwrap_err();
        assert!(!error.to_string().is_empty());
    }

    #[test]
    fn bridge_queues_multiple_commands() {
        let dir = TempDir::new("queue");
        let socket = dir.path.join("instance.sock");
        let bridge = InstanceBridge::bind(&socket).unwrap();
        let files = InstanceCommand::OpenFiles(vec![PathBuf::from("/tmp/a.zip")]);
        InstanceBridge::send(&socket, &files).unwrap();
        InstanceBridge::send(&socket, &InstanceCommand::Focus).unwrap();
        assert_eq!(receive(&bridge), files);
        assert_eq!(receive(&bridge), InstanceCommand::Focus);
    }
}
