use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const INSTANCE_SEND_RETRY_TIMEOUT: Duration = Duration::from_secs(1);
pub const INSTANCE_SEND_RETRY_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub enum InstanceError {
    AlreadyRunning,
    Io(io::Error),
}

impl fmt::Display for InstanceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => formatter.write_str("another instance is already running"),
            Self::Io(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for InstanceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::AlreadyRunning => None,
            Self::Io(error) => Some(error),
        }
    }
}

impl From<io::Error> for InstanceError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct SingleInstance {
    #[cfg(unix)]
    lock: File,
    #[cfg(not(unix))]
    _lock: File,
    #[cfg(not(unix))]
    path: PathBuf,
}

impl SingleInstance {
    pub fn acquire(lock_dir: &Path, instance_id: &str) -> Result<Self, InstanceError> {
        fs::create_dir_all(lock_dir)?;
        let path = lock_dir.join(format!("{instance_id}.lock"));
        acquire_lock(path)
    }
}

#[cfg(unix)]
fn acquire_lock(path: PathBuf) -> Result<SingleInstance, InstanceError> {
    use std::os::fd::AsRawFd;

    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let result = unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if result == -1 {
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::WouldBlock {
            return Err(InstanceError::AlreadyRunning);
        }
        return Err(InstanceError::Io(error));
    }
    Ok(SingleInstance { lock })
}

#[cfg(not(unix))]
fn acquire_lock(path: PathBuf) -> Result<SingleInstance, InstanceError> {
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(_lock) => Ok(SingleInstance { _lock, path }),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            Err(InstanceError::AlreadyRunning)
        }
        Err(error) => Err(InstanceError::Io(error)),
    }
}

#[cfg(unix)]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;

        let _ = unsafe { libc::flock(self.lock.as_raw_fd(), libc::LOCK_UN) };
    }
}

#[cfg(not(unix))]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstanceCommand {
    OpenFiles(Vec<PathBuf>),
    Focus,
}

#[cfg(unix)]
mod bridge {
    use super::InstanceCommand;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::fs;
    use std::io::{self, Read, Write};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Duration, Instant};

    const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
    const FOCUS_TAG: u8 = 0;
    const OPEN_FILES_TAG: u8 = 1;

    pub struct InstanceBridge {
        path: PathBuf,
        listener: UnixListener,
        state: RefCell<BridgeState>,
    }

    struct BridgeState {
        clients: Vec<PendingClient>,
        queue: VecDeque<InstanceCommand>,
    }

    struct PendingClient {
        stream: UnixStream,
        buffer: Vec<u8>,
    }

    impl InstanceBridge {
        pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
            let path = path.as_ref().to_path_buf();
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            if fs::symlink_metadata(&path).is_ok() {
                if UnixStream::connect(&path).is_ok() {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "instance bridge is already listening",
                    ));
                }
                match fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            let listener = UnixListener::bind(&path)?;
            listener.set_nonblocking(true)?;
            Ok(Self {
                path,
                listener,
                state: RefCell::new(BridgeState {
                    clients: Vec::new(),
                    queue: VecDeque::new(),
                }),
            })
        }

        pub fn send(path: impl AsRef<Path>, command: &InstanceCommand) -> io::Result<()> {
            let mut stream = UnixStream::connect(path.as_ref())?;
            stream.write_all(&encode_command(command))?;
            stream.flush()
        }

        pub fn send_retrying(
            path: impl AsRef<Path>,
            command: &InstanceCommand,
            timeout: Duration,
            interval: Duration,
        ) -> io::Result<()> {
            let path = path.as_ref();
            let deadline = Instant::now() + timeout;
            loop {
                match Self::send(path, command) {
                    Ok(()) => return Ok(()),
                    Err(error)
                        if error.kind() == io::ErrorKind::Unsupported
                            || Instant::now() >= deadline =>
                    {
                        return Err(error);
                    }
                    Err(_) => {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        if remaining.is_zero() {
                            continue;
                        }
                        thread::sleep(interval.min(remaining));
                    }
                }
            }
        }

        pub fn try_recv(&self) -> Option<InstanceCommand> {
            let mut state = self.state.borrow_mut();
            if let Some(command) = state.queue.pop_front() {
                return Some(command);
            }
            loop {
                match self.listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(true);
                        state.clients.push(PendingClient {
                            stream,
                            buffer: Vec::new(),
                        });
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
            let mut received = VecDeque::new();
            let mut remaining = Vec::new();
            for mut client in state.clients.drain(..) {
                let mut chunk = [0u8; 4096];
                loop {
                    match client.stream.read(&mut chunk) {
                        Ok(0) => {
                            received.extend(parse_frames(&mut client.buffer));
                            break;
                        }
                        Ok(count) => {
                            client.buffer.extend_from_slice(&chunk[..count]);
                            let commands = parse_frames(&mut client.buffer);
                            if !commands.is_empty() {
                                received.extend(commands);
                                break;
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            received.extend(parse_frames(&mut client.buffer));
                            remaining.push(client);
                            break;
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            }
            state.clients = remaining;
            let first = received.pop_front()?;
            state.queue.extend(received);
            Some(first)
        }
    }

    impl Drop for InstanceBridge {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn encode_command(command: &InstanceCommand) -> Vec<u8> {
        let mut payload = Vec::new();
        match command {
            InstanceCommand::Focus => payload.push(FOCUS_TAG),
            InstanceCommand::OpenFiles(paths) => {
                payload.push(OPEN_FILES_TAG);
                payload.extend_from_slice(&(paths.len() as u32).to_le_bytes());
                for path in paths {
                    let bytes = path.as_os_str().as_bytes();
                    payload.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                    payload.extend_from_slice(bytes);
                }
            }
        }
        let mut frame = Vec::with_capacity(4 + payload.len());
        frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        frame.extend_from_slice(&payload);
        frame
    }

    fn parse_frames(buffer: &mut Vec<u8>) -> Vec<InstanceCommand> {
        let mut commands = Vec::new();
        loop {
            if buffer.len() < 4 {
                break;
            }
            let length = u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as usize;
            if length > MAX_FRAME_BYTES {
                buffer.clear();
                break;
            }
            if buffer.len() < 4 + length {
                break;
            }
            if let Some(command) = decode_payload(&buffer[4..4 + length]) {
                commands.push(command);
            }
            buffer.drain(..4 + length);
        }
        commands
    }

    fn decode_payload(payload: &[u8]) -> Option<InstanceCommand> {
        match payload.first().copied()? {
            FOCUS_TAG if payload.len() == 1 => Some(InstanceCommand::Focus),
            OPEN_FILES_TAG => decode_open_files(&payload[1..]),
            _ => None,
        }
    }

    fn decode_open_files(bytes: &[u8]) -> Option<InstanceCommand> {
        if bytes.len() < 4 {
            return None;
        }
        let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        let mut cursor = 4;
        let mut paths = Vec::new();
        for _ in 0..count {
            if bytes.len() - cursor < 4 {
                return None;
            }
            let length = u32::from_le_bytes([
                bytes[cursor],
                bytes[cursor + 1],
                bytes[cursor + 2],
                bytes[cursor + 3],
            ]) as usize;
            cursor += 4;
            if bytes.len() - cursor < length {
                return None;
            }
            let path_bytes = bytes[cursor..cursor + length].to_vec();
            paths.push(PathBuf::from(std::ffi::OsString::from_vec(path_bytes)));
            cursor += length;
        }
        if cursor != bytes.len() {
            return None;
        }
        Some(InstanceCommand::OpenFiles(paths))
    }
}

#[cfg(unix)]
pub use bridge::InstanceBridge;

#[cfg(not(unix))]
pub struct InstanceBridge;

#[cfg(not(unix))]
impl InstanceBridge {
    pub fn bind(_path: impl AsRef<Path>) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "instance bridge requires Unix domain sockets",
        ))
    }

    pub fn send(_path: impl AsRef<Path>, _command: &InstanceCommand) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "instance bridge requires Unix domain sockets",
        ))
    }

    pub fn send_retrying(
        path: impl AsRef<Path>,
        command: &InstanceCommand,
        _timeout: Duration,
        _interval: Duration,
    ) -> io::Result<()> {
        Self::send(path, command)
    }

    pub fn try_recv(&self) -> Option<InstanceCommand> {
        None
    }
}
