use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use lapcraft_app::VerifiedUpdate;

use crate::update_feed::{UpdateAssetError, verify_staged_bundle, verify_update_asset_file};

pub const PACKAGE_MANAGER_ENV: &str = "LAPCRAFT_PACKAGE_MANAGER";
const APPIMAGE_ENV: &str = "APPIMAGE";
const DEFAULT_PACKAGE_MANAGER: &str = "AUR";
const STAGED_SUFFIX: &str = ".update-new";
const BACKUP_SUFFIX: &str = ".update-backup";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallPlatform {
    MacOs,
    Linux,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallPlan {
    MacOsAppBundle {
        installed_app: PathBuf,
        staged_app: PathBuf,
    },
    LinuxAppImage {
        installed_path: PathBuf,
    },
    PackageManagerOwned {
        manager: String,
    },
}

impl InstallPlan {
    pub fn for_current_app(staged_root: &Path) -> Result<Self, InstallError> {
        let current_exe = std::env::current_exe()
            .map_err(|error| InstallError::CurrentExecutable(error.to_string()))?;
        let platform = if cfg!(target_os = "macos") {
            InstallPlatform::MacOs
        } else {
            InstallPlatform::Linux
        };
        Self::resolve(platform, &current_exe, staged_root, |key| {
            std::env::var_os(key)
        })
    }

    pub fn resolve<F>(
        platform: InstallPlatform,
        current_exe: &Path,
        staged_root: &Path,
        env: F,
    ) -> Result<Self, InstallError>
    where
        F: Fn(&str) -> Option<OsString>,
    {
        if let Some(manager) = env(PACKAGE_MANAGER_ENV)
            .map(|value| value.to_string_lossy().trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            return Ok(Self::PackageManagerOwned { manager });
        }
        match platform {
            InstallPlatform::Linux => match env(APPIMAGE_ENV) {
                Some(path) if !path.is_empty() => Ok(Self::LinuxAppImage {
                    installed_path: PathBuf::from(path),
                }),
                _ => Ok(Self::PackageManagerOwned {
                    manager: DEFAULT_PACKAGE_MANAGER.to_owned(),
                }),
            },
            InstallPlatform::MacOs => {
                let installed_app = app_bundle_from_executable(current_exe)
                    .ok_or_else(|| InstallError::NoAppBundle(current_exe.to_path_buf()))?;
                let bundle_name = installed_app
                    .file_name()
                    .ok_or_else(|| InstallError::InvalidTarget(installed_app.clone()))?;
                Ok(Self::MacOsAppBundle {
                    staged_app: staged_root.join(bundle_name),
                    installed_app,
                })
            }
        }
    }
}

fn app_bundle_from_executable(executable: &Path) -> Option<PathBuf> {
    executable
        .ancestors()
        .find(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        })
        .map(Path::to_path_buf)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelaunchCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl RelaunchCommand {
    pub fn new(
        program: impl Into<PathBuf>,
        args: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    pub fn spawn(&self) -> io::Result<Child> {
        Command::new(&self.program).args(&self.args).spawn()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed {
        installed_path: PathBuf,
        relaunch: RelaunchCommand,
    },
    PackageManagerOwned {
        manager: String,
    },
}

impl InstallOutcome {
    pub fn installed_path(&self) -> Option<&Path> {
        match self {
            Self::Installed { installed_path, .. } => Some(installed_path),
            Self::PackageManagerOwned { .. } => None,
        }
    }

    pub fn relaunch_command(&self) -> Option<&RelaunchCommand> {
        match self {
            Self::Installed { relaunch, .. } => Some(relaunch),
            Self::PackageManagerOwned { .. } => None,
        }
    }

    pub fn package_manager(&self) -> Option<&str> {
        match self {
            Self::Installed { .. } => None,
            Self::PackageManagerOwned { manager } => Some(manager),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    Verification(UpdateAssetError),
    CurrentExecutable(String),
    NoAppBundle(PathBuf),
    MissingInstalled(PathBuf),
    MissingSource(PathBuf),
    ExpectedFile(PathBuf),
    ExpectedDirectory(PathBuf),
    SamePath(PathBuf),
    StagedDigestMissing(PathBuf),
    StagedDigestMismatch {
        expected: String,
        actual: String,
    },
    InvalidTarget(PathBuf),
    Io {
        operation: &'static str,
        path: PathBuf,
        message: String,
    },
    SwapFailed {
        path: PathBuf,
        message: String,
    },
    RollbackFailed {
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verification(error) => write!(formatter, "{error}"),
            Self::CurrentExecutable(message) => {
                write!(formatter, "could not locate the running app: {message}")
            }
            Self::NoAppBundle(path) => {
                write!(formatter, "no app bundle contains {}", path.display())
            }
            Self::MissingInstalled(path) => {
                write!(formatter, "installed app not found at {}", path.display())
            }
            Self::MissingSource(path) => {
                write!(formatter, "update source not found at {}", path.display())
            }
            Self::ExpectedFile(path) => {
                write!(formatter, "expected a file at {}", path.display())
            }
            Self::ExpectedDirectory(path) => {
                write!(formatter, "expected a directory at {}", path.display())
            }
            Self::SamePath(path) => write!(
                formatter,
                "update source and installed app share the path {}",
                path.display()
            ),
            Self::StagedDigestMissing(path) => write!(
                formatter,
                "update manifest has no staged bundle digest for {}",
                path.display()
            ),
            Self::StagedDigestMismatch { expected, actual } => write!(
                formatter,
                "staged app bundle checksum mismatch: expected {expected}, got {actual}"
            ),
            Self::InvalidTarget(path) => {
                write!(formatter, "cannot replace the app at {}", path.display())
            }
            Self::Io {
                operation,
                path,
                message,
            } => write!(
                formatter,
                "{operation} failed for {}: {message}",
                path.display()
            ),
            Self::SwapFailed { path, message } => write!(
                formatter,
                "could not replace {}, restored the previous app: {message}",
                path.display()
            ),
            Self::RollbackFailed { path, message } => write!(
                formatter,
                "could not replace {} and could not restore the previous app: {message}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for InstallError {}

impl From<UpdateAssetError> for InstallError {
    fn from(error: UpdateAssetError) -> Self {
        Self::Verification(error)
    }
}

pub trait InstallFileOps {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn swap(&self, first: &Path, second: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    fn remove_dir_all(&self, path: &Path) -> io::Result<()>;
    fn copy_file(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy_dir_all(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn set_executable(&self, path: &Path) -> io::Result<()>;
    fn sync_dir(&self, path: &Path) -> io::Result<()>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemInstallFileOps;

impl InstallFileOps for SystemInstallFileOps {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn swap(&self, first: &Path, second: &Path) -> io::Result<()> {
        swap_paths(first, second)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        match fs::remove_dir_all(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn copy_file(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::copy(from, to).map(|_| ())
    }

    fn copy_dir_all(&self, from: &Path, to: &Path) -> io::Result<()> {
        copy_dir_recursive(from, to)
    }

    fn set_executable(&self, path: &Path) -> io::Result<()> {
        set_executable_permissions(path)
    }

    fn sync_dir(&self, path: &Path) -> io::Result<()> {
        sync_directory(path)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn swap_paths(first: &Path, second: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let first_path = CString::new(first.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains a null byte"))?;
    let second_path = CString::new(second.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains a null byte"))?;
    #[cfg(target_os = "macos")]
    let result = unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            first_path.as_ptr(),
            libc::AT_FDCWD,
            second_path.as_ptr(),
            libc::RENAME_SWAP,
        )
    };
    #[cfg(target_os = "linux")]
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            first_path.as_ptr(),
            libc::AT_FDCWD,
            second_path.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn swap_paths(first: &Path, second: &Path) -> io::Result<()> {
    let _ = (first, second);
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "atomic path swap is not supported on this platform",
    ))
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(path: &Path) -> io::Result<()> {
    let _ = path;
    Ok(())
}

#[cfg(unix)]
fn set_executable_permissions(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn set_executable_permissions(path: &Path) -> io::Result<()> {
    let _ = path;
    Ok(())
}

fn copy_dir_recursive(from: &Path, to: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(from)?;
    fs::create_dir_all(to)?;
    let entries = fs::read_dir(from)?;
    for entry in entries {
        let entry = entry?;
        let source = entry.path();
        let destination = to.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            copy_symlink(&source, &destination)?;
        } else if file_type.is_dir() {
            copy_dir_recursive(&source, &destination)?;
        } else if file_type.is_file() {
            fs::copy(&source, &destination)?;
            let permissions = fs::metadata(&source)?.permissions();
            fs::set_permissions(&destination, permissions)?;
        } else {
            return Err(io::Error::other("unsupported file type in app bundle"));
        }
    }
    fs::set_permissions(to, metadata.permissions())?;
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(from: &Path, to: &Path) -> io::Result<()> {
    let target = fs::read_link(from)?;
    std::os::unix::fs::symlink(target, to)
}

#[cfg(not(unix))]
fn copy_symlink(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to).map(|_| ())
}

pub trait MacBundleExtractor {
    fn extract(&self, artifact: &Path, staged_app: &Path) -> Result<(), InstallError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemMacBundleExtractor;

impl MacBundleExtractor for SystemMacBundleExtractor {
    fn extract(&self, artifact: &Path, staged_app: &Path) -> Result<(), InstallError> {
        extract_mac_bundle_with_hdiutil(artifact, staged_app)
    }
}

fn extract_mac_bundle_with_hdiutil(artifact: &Path, staged_app: &Path) -> Result<(), InstallError> {
    let parent = staged_app
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(io_error("create update staging directory", parent))?;
    let bundle_name = staged_app
        .file_name()
        .ok_or_else(|| InstallError::InvalidTarget(staged_app.to_path_buf()))?;
    let mount_name = format!(
        ".{}.update-mount",
        bundle_name.to_string_lossy().trim_start_matches('.')
    );
    let mount_point = parent.join(mount_name);
    let _ = remove_existing_path(&mount_point);
    fs::create_dir_all(&mount_point)
        .map_err(io_error("create update mount point", &mount_point))?;
    let attach = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount_point)
        .arg(artifact)
        .output();
    match attach {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            let _ = fs::remove_dir_all(&mount_point);
            return Err(InstallError::Io {
                operation: "attach update image",
                path: artifact.to_path_buf(),
                message: output_message(&output),
            });
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&mount_point);
            return Err(io_error("attach update image", artifact)(error));
        }
    }
    let extract_result = (|| -> Result<(), InstallError> {
        let source = locate_app_bundle(&mount_point, bundle_name)?;
        remove_existing_path(staged_app)?;
        if let Err(error) = copy_dir_recursive(&source, staged_app) {
            let _ = remove_existing_path(staged_app);
            return Err(io_error("copy staged app bundle", staged_app)(error));
        }
        Ok(())
    })();
    let detach = Command::new("/usr/bin/hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mount_point)
        .output();
    let _ = fs::remove_dir_all(&mount_point);
    extract_result?;
    match detach {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(InstallError::Io {
            operation: "detach update image",
            path: artifact.to_path_buf(),
            message: output_message(&output),
        }),
        Err(error) => Err(io_error("detach update image", artifact)(error)),
    }
}

fn locate_app_bundle(
    mount_point: &Path,
    expected_name: &std::ffi::OsStr,
) -> Result<PathBuf, InstallError> {
    let expected = mount_point.join(expected_name);
    if expected.is_dir() {
        return Ok(expected);
    }
    let entries =
        fs::read_dir(mount_point).map_err(io_error("inspect mounted update image", mount_point))?;
    for entry in entries {
        let entry = entry.map_err(io_error("inspect mounted update image", mount_point))?;
        let path = entry.path();
        if path.is_dir()
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        {
            return Ok(path);
        }
    }
    Err(InstallError::Io {
        operation: "locate app bundle in update image",
        path: mount_point.to_path_buf(),
        message: format!("no {} bundle found", expected_name.to_string_lossy()),
    })
}

fn output_message(output: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    if stderr.is_empty() {
        format!("hdiutil exited with {}", output.status)
    } else {
        stderr.to_owned()
    }
}

fn remove_existing_path(path: &Path) -> Result<(), InstallError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => {
            fs::remove_dir_all(path).map_err(io_error("remove old update staging", path))
        }
        Ok(_) => fs::remove_file(path).map_err(io_error("remove old update staging", path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error("inspect update staging", path)(error)),
    }
}

pub fn clear_staged_update(plan: &InstallPlan) -> Result<(), InstallError> {
    match plan {
        InstallPlan::MacOsAppBundle { staged_app, .. } => remove_existing_path(staged_app),
        InstallPlan::LinuxAppImage { .. } | InstallPlan::PackageManagerOwned { .. } => Ok(()),
    }
}

pub fn install_verified_update(
    plan: &InstallPlan,
    downloaded_path: &Path,
    update: &VerifiedUpdate,
) -> Result<InstallOutcome, InstallError> {
    install_verified_update_with_extractor(
        plan,
        downloaded_path,
        update,
        &SystemInstallFileOps,
        &SystemMacBundleExtractor,
    )
}

pub fn install_verified_update_with(
    plan: &InstallPlan,
    downloaded_path: &Path,
    update: &VerifiedUpdate,
    ops: &dyn InstallFileOps,
) -> Result<InstallOutcome, InstallError> {
    install_verified_update_with_extractor(
        plan,
        downloaded_path,
        update,
        ops,
        &SystemMacBundleExtractor,
    )
}

pub fn install_verified_update_with_extractor(
    plan: &InstallPlan,
    downloaded_path: &Path,
    update: &VerifiedUpdate,
    ops: &dyn InstallFileOps,
    extractor: &dyn MacBundleExtractor,
) -> Result<InstallOutcome, InstallError> {
    match plan {
        InstallPlan::PackageManagerOwned { manager } => Ok(InstallOutcome::PackageManagerOwned {
            manager: manager.clone(),
        }),
        InstallPlan::LinuxAppImage { installed_path } => {
            verify_update_asset_file(downloaded_path, &update.manifest)?;
            install_appimage(installed_path, downloaded_path, ops)?;
            Ok(InstallOutcome::Installed {
                installed_path: installed_path.clone(),
                relaunch: RelaunchCommand::new(installed_path.clone(), Vec::<OsString>::new()),
            })
        }
        InstallPlan::MacOsAppBundle {
            installed_app,
            staged_app,
        } => {
            verify_update_asset_file(downloaded_path, &update.manifest)?;
            let staged_sha256 = update
                .manifest
                .staged_sha256
                .as_deref()
                .ok_or_else(|| InstallError::StagedDigestMissing(staged_app.clone()))?;
            match fs::symlink_metadata(staged_app) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    extractor.extract(downloaded_path, staged_app)?;
                }
                Err(error) => return Err(io_error("inspect staged app bundle", staged_app)(error)),
            }
            install_app_bundle(installed_app, staged_app, staged_sha256, ops)?;
            Ok(InstallOutcome::Installed {
                installed_path: installed_app.clone(),
                relaunch: RelaunchCommand::new(
                    "/usr/bin/open",
                    [
                        OsString::from("-n"),
                        installed_app.as_os_str().to_os_string(),
                    ],
                ),
            })
        }
    }
}

fn install_appimage(
    installed_path: &Path,
    downloaded_path: &Path,
    ops: &dyn InstallFileOps,
) -> Result<(), InstallError> {
    ensure_regular_file(downloaded_path)?;
    let new_path = sibling_path(installed_path, STAGED_SUFFIX)?;
    let backup_path = sibling_path(installed_path, BACKUP_SUFFIX)?;
    recover_interrupted(installed_path, &new_path, &backup_path, false, ops)?;
    ensure_existing_file(installed_path)?;
    ensure_distinct(downloaded_path, installed_path)?;
    stage_file(downloaded_path, &new_path, ops)?;
    if let Err(error) = ops.set_executable(&new_path) {
        let _ = ops.remove_file(&new_path);
        return Err(io_error("make update executable", &new_path)(error));
    }
    if let Err(error) = ops.rename(&new_path, installed_path) {
        let _ = ops.remove_file(&new_path);
        return Err(InstallError::SwapFailed {
            path: installed_path.to_path_buf(),
            message: error.to_string(),
        });
    }
    sync_parent(installed_path, ops).map_err(io_error("sync app directory", installed_path))?;
    Ok(())
}

fn install_app_bundle(
    installed_app: &Path,
    staged_app: &Path,
    expected_sha256: &str,
    ops: &dyn InstallFileOps,
) -> Result<(), InstallError> {
    ensure_directory(staged_app)?;
    let new_path = sibling_path(installed_app, STAGED_SUFFIX)?;
    let backup_path = sibling_path(installed_app, BACKUP_SUFFIX)?;
    recover_interrupted(installed_app, &new_path, &backup_path, true, ops)?;
    ensure_existing_directory(installed_app)?;
    ensure_distinct(staged_app, installed_app)?;
    stage_directory(staged_app, &new_path, ops)?;
    if let Err(error) = verify_staged_bundle(&new_path, expected_sha256) {
        let _ = remove_kind(&new_path, true, ops);
        return Err(match error {
            UpdateAssetError::HashMismatch { expected, actual } => {
                InstallError::StagedDigestMismatch { expected, actual }
            }
            error => InstallError::Verification(error),
        });
    }
    if let Err(error) = ops.swap(&new_path, installed_app) {
        let _ = remove_kind(&new_path, true, ops);
        return Err(InstallError::SwapFailed {
            path: installed_app.to_path_buf(),
            message: error.to_string(),
        });
    }
    if let Err(error) = sync_parent(installed_app, ops) {
        let restored = rollback_swap(&new_path, installed_app, ops);
        let _ = remove_kind(&new_path, true, ops);
        return Err(swap_failure(installed_app, error.to_string(), restored));
    }
    if let Err(error) = ops.rename(&new_path, &backup_path) {
        let restored = rollback_swap(&new_path, installed_app, ops);
        let _ = remove_kind(&new_path, true, ops);
        return Err(swap_failure(installed_app, error.to_string(), restored));
    }
    if let Err(error) = sync_parent(installed_app, ops) {
        let restored = rollback_swap(&backup_path, installed_app, ops);
        let _ = remove_kind(&backup_path, true, ops);
        return Err(swap_failure(installed_app, error.to_string(), restored));
    }
    let _ = remove_kind(&backup_path, true, ops);
    Ok(())
}

fn rollback_swap(staged: &Path, target: &Path, ops: &dyn InstallFileOps) -> io::Result<()> {
    ops.swap(staged, target)?;
    sync_parent(target, ops)
}

fn stage_file(
    source: &Path,
    destination: &Path,
    ops: &dyn InstallFileOps,
) -> Result<(), InstallError> {
    if let Err(error) = ops.copy_file(source, destination) {
        let _ = ops.remove_file(destination);
        return Err(io_error("stage update file", destination)(error));
    }
    Ok(())
}

fn stage_directory(
    source: &Path,
    destination: &Path,
    ops: &dyn InstallFileOps,
) -> Result<(), InstallError> {
    if let Err(error) = ops.copy_dir_all(source, destination) {
        let _ = ops.remove_dir_all(destination);
        return Err(io_error("stage app bundle", destination)(error));
    }
    Ok(())
}

fn swap_failure(target: &Path, message: String, restored: io::Result<()>) -> InstallError {
    match restored {
        Ok(()) => InstallError::SwapFailed {
            path: target.to_path_buf(),
            message,
        },
        Err(restore_error) => InstallError::RollbackFailed {
            path: target.to_path_buf(),
            message: restore_error.to_string(),
        },
    }
}

fn sync_parent(path: &Path, ops: &dyn InstallFileOps) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ops.sync_dir(parent)
}

fn recover_interrupted(
    target: &Path,
    staged: &Path,
    backup: &Path,
    directory: bool,
    ops: &dyn InstallFileOps,
) -> Result<(), InstallError> {
    let target_exists = symlink_exists(target);
    let backup_exists = symlink_exists(backup);
    if !target_exists && backup_exists {
        ops.rename(backup, target)
            .map_err(io_error("restore previous app", target))?;
        sync_parent(target, ops).map_err(io_error("sync app directory", target))?;
    } else if target_exists && backup_exists {
        remove_kind(backup, directory, ops)?;
    }
    if symlink_exists(staged) {
        remove_kind(staged, directory, ops)?;
    }
    Ok(())
}

pub fn recover_interrupted_update(plan: &InstallPlan) -> Result<(), InstallError> {
    recover_interrupted_update_with(plan, &SystemInstallFileOps)
}

pub fn recover_interrupted_update_with(
    plan: &InstallPlan,
    ops: &dyn InstallFileOps,
) -> Result<(), InstallError> {
    match plan {
        InstallPlan::PackageManagerOwned { .. } => Ok(()),
        InstallPlan::LinuxAppImage { installed_path } => {
            let staged = sibling_path(installed_path, STAGED_SUFFIX)?;
            let backup = sibling_path(installed_path, BACKUP_SUFFIX)?;
            recover_interrupted(installed_path, &staged, &backup, false, ops)
        }
        InstallPlan::MacOsAppBundle { installed_app, .. } => {
            let staged = sibling_path(installed_app, STAGED_SUFFIX)?;
            let backup = sibling_path(installed_app, BACKUP_SUFFIX)?;
            recover_interrupted(installed_app, &staged, &backup, true, ops)
        }
    }
}

fn remove_kind(path: &Path, directory: bool, ops: &dyn InstallFileOps) -> Result<(), InstallError> {
    if !symlink_exists(path) {
        return Ok(());
    }
    let result = if directory {
        ops.remove_dir_all(path)
    } else {
        ops.remove_file(path)
    };
    result.map_err(io_error("remove update backup", path))
}

fn ensure_regular_file(path: &Path) -> Result<(), InstallError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(InstallError::ExpectedFile(path.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(InstallError::MissingSource(path.to_path_buf()))
        }
        Err(error) => Err(InstallError::Io {
            operation: "inspect update source",
            path: path.to_path_buf(),
            message: error.to_string(),
        }),
    }
}

fn ensure_existing_file(path: &Path) -> Result<(), InstallError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(InstallError::ExpectedFile(path.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(InstallError::MissingInstalled(path.to_path_buf()))
        }
        Err(error) => Err(InstallError::Io {
            operation: "inspect installed app",
            path: path.to_path_buf(),
            message: error.to_string(),
        }),
    }
}

fn ensure_directory(path: &Path) -> Result<(), InstallError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(InstallError::ExpectedDirectory(path.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(InstallError::MissingSource(path.to_path_buf()))
        }
        Err(error) => Err(InstallError::Io {
            operation: "inspect app bundle",
            path: path.to_path_buf(),
            message: error.to_string(),
        }),
    }
}

fn ensure_existing_directory(path: &Path) -> Result<(), InstallError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(InstallError::ExpectedDirectory(path.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(InstallError::MissingInstalled(path.to_path_buf()))
        }
        Err(error) => Err(InstallError::Io {
            operation: "inspect installed app",
            path: path.to_path_buf(),
            message: error.to_string(),
        }),
    }
}

fn ensure_distinct(source: &Path, target: &Path) -> Result<(), InstallError> {
    if source == target {
        return Err(InstallError::SamePath(target.to_path_buf()));
    }
    if let (Ok(source), Ok(target)) = (fs::canonicalize(source), fs::canonicalize(target))
        && source == target
    {
        return Err(InstallError::SamePath(target));
    }
    Ok(())
}

fn sibling_path(target: &Path, suffix: &str) -> Result<PathBuf, InstallError> {
    let name = target
        .file_name()
        .ok_or_else(|| InstallError::InvalidTarget(target.to_path_buf()))?;
    let mut sibling = name.to_os_string();
    sibling.push(suffix);
    Ok(target.with_file_name(sibling))
}

fn symlink_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn io_error<'a>(
    operation: &'static str,
    path: &'a Path,
) -> impl FnOnce(io::Error) -> InstallError + 'a {
    move |error| InstallError::Io {
        operation,
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}
