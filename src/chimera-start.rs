use std::env;
use std::ffi::{OsStr, OsString, c_int};
use std::fs::{self, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, BufRead, BufReader, Error, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const CHIMERA: &str = "/usr/local/bin/chimera";
const STATE_ROOT: &str = "/var/lib/chimera";
const PACKAGED_EXTERNALS: &str = "/opt/chimera/externals";
const NODE_STAGING_NAME: &str = ".node.chimera-docker.tmp";

// Linux fcntl(2) command shared by the supported amd64 and arm64 targets.
const F_SETFD: c_int = 2;

unsafe extern "C" {
    fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("chimera-start: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let mut native = Command::new(CHIMERA);
    native.args(&args);

    let subcommand = args.first().and_then(|arg| arg.to_str());
    if !matches!(
        subcommand,
        Some("start" | "register" | "unregister" | "status")
    ) || args.iter().any(|arg| arg == "--help" || arg == "-h")
    {
        return Err(native.exec());
    }

    let root = match option_value(&args, "--root")? {
        Some(root) => PathBuf::from(root),
        None => {
            native.args(["--root", STATE_ROOT]);
            PathBuf::from(STATE_ROOT)
        }
    };
    if subcommand == Some("status") {
        return Err(native.exec());
    }

    fs::create_dir_all(&root)?;
    let lock = lock_state(&root)?;
    // The volume lock is authoritative across Docker PID namespaces. A PID in
    // a previous container's snapshot can identify a different live process.
    for filename in ["chimera.pid", "state.json", "state.json.tmp"] {
        remove_file_if_present(&root.join(filename))?;
    }

    if subcommand == Some("start") {
        if root.join("config.toml").is_file() {
            install_node(Path::new(PACKAGED_EXTERNALS), &root)?;
        }
    } else {
        let name = registration_name(&args)?;
        check_registration(&root, name, subcommand == Some("register"))?;
    }

    // Keep the lock in the native process so Tini sends signals to Chimera
    // directly. Docker tears down remaining processes in the container's PID
    // namespace when Tini exits, including any job that inherited the fd.
    inherit_lock(&lock)?;
    Err(native.exec())
}

fn option_value<'a>(args: &'a [OsString], option: &str) -> io::Result<Option<&'a OsStr>> {
    let equals = format!("{option}=");
    let mut result = None;
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        }
        let value = if arg == option {
            args.next().map(OsString::as_os_str).ok_or_else(|| {
                Error::new(ErrorKind::InvalidInput, format!("{option} needs a value"))
            })?
        } else if let Some(value) = arg.as_bytes().strip_prefix(equals.as_bytes()) {
            OsStr::from_bytes(value)
        } else {
            continue;
        };
        if value.is_empty() || result.replace(value).is_some() {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!("{option} needs exactly one nonempty value"),
            ));
        }
    }
    Ok(result)
}

fn lock_state(root: &Path) -> io::Result<File> {
    let path = root.join(".chimera-docker.lock");
    if let Ok(metadata) = fs::symlink_metadata(&path)
        && !metadata.is_file()
    {
        return Err(Error::other(format!(
            "expected a lock file at {}",
            path.display()
        )));
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .open(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Error::new(
            ErrorKind::WouldBlock,
            format!(
                "{} is in use. Stop Chimera before starting another instance or changing registrations.",
                root.display()
            ),
        )),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

fn inherit_lock(lock: &File) -> io::Result<()> {
    // SAFETY: the fd belongs to the live File. F_SETFD with a zero integer
    // clears FD_CLOEXEC without altering the underlying open-file description.
    if unsafe { fcntl(lock.as_raw_fd(), F_SETFD, 0 as c_int) } < 0 {
        return Err(Error::last_os_error());
    }
    Ok(())
}

fn registration_name(args: &[OsString]) -> io::Result<&str> {
    if let Some(name) = option_value(args, "--name")?.and_then(OsStr::to_str)
        && Path::new(name).file_name() == Some(OsStr::new(name))
        && !name.chars().any(char::is_control)
    {
        return Ok(name);
    }
    Err(Error::new(
        ErrorKind::InvalidInput,
        "--name must be a single nonempty name without slashes or control characters",
    ))
}

fn check_registration(root: &Path, name: &str, registering: bool) -> io::Result<()> {
    let runners = root.join("runners");
    if let Ok(metadata) = fs::symlink_metadata(&runners)
        && !metadata.is_dir()
    {
        return Err(Error::other(format!(
            "expected a directory at {}",
            runners.display()
        )));
    }
    let runner = runners.join(name);
    match fs::symlink_metadata(&runner) {
        Ok(_) if registering => return Err(duplicate_runner(name)),
        Ok(metadata) if !metadata.is_dir() => {
            return Err(Error::other(format!(
                "expected a directory at {}",
                runner.display()
            )));
        }
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    // Native registration currently falls back to an empty configuration when
    // loading fails. Ask the native CLI to validate it before any changes.
    let status = Command::new(CHIMERA)
        .args(["status", "--root"])
        .arg(root)
        .output()?;
    if !status.status.success() {
        return Err(Error::other(format!(
            "could not validate configuration at {}: {}",
            root.display(),
            String::from_utf8_lossy(&status.stderr).trim()
        )));
    }
    if registering && is_configured(&status.stdout, name) {
        return Err(duplicate_runner(name));
    }
    Ok(())
}

fn is_configured(status: &[u8], name: &str) -> bool {
    String::from_utf8_lossy(status).lines().any(|line| {
        line.strip_prefix("  ")
            .and_then(|line| line.rsplit_once(": "))
            .is_some_and(|(existing, _)| existing.eq_ignore_ascii_case(name))
    })
}

fn duplicate_runner(name: &str) -> Error {
    Error::new(
        ErrorKind::AlreadyExists,
        format!("runner {name:?} already exists in this state directory"),
    )
}

fn install_node(packaged: &Path, root: &Path) -> io::Result<()> {
    let arch = match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        arch => return Err(Error::other(format!("unsupported architecture {arch}"))),
    };
    let externals = root.join("externals");
    ensure_directory(&externals)?;
    let node24 = node_bin_dir(&externals, 24, arch)?;
    let node20 = node_bin_dir(&externals, 20, arch)?;
    install_binary(&packaged.join("node24/bin/node"), &node24)?;
    // Current Actions runners execute node20 actions with Node 24. A hard link
    // preserves the legacy filename, including when a job container bind-mounts
    // externals at a different path, without storing a second copy of Node.
    install_node_alias(&node24.join("node"), &node20)
}

fn node_bin_dir(externals: &Path, major: u32, arch: &str) -> io::Result<PathBuf> {
    let runtime = externals.join(format!("node{major}-linux-{arch}"));
    ensure_directory(&runtime)?;
    let bin = runtime.join("bin");
    ensure_directory(&bin)?;
    Ok(bin)
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error)
            if error.kind() == ErrorKind::AlreadyExists && fs::symlink_metadata(path)?.is_dir() =>
        {
            Ok(())
        }
        Err(error) => Err(Error::new(
            error.kind(),
            format!("creating directory {}: {error}", path.display()),
        )),
    }
}

fn install_binary(bundled: &Path, bin: &Path) -> io::Result<()> {
    let node = bin.join("node");
    if let Some(metadata) = node_metadata(&node)?
        && metadata.permissions().mode() & 0o7777 == 0o755
        && binaries_match(bundled, &node)?
    {
        return Ok(());
    }

    let staging = bin.join(NODE_STAGING_NAME);
    remove_file_if_present(&staging)?;
    let mut source = File::open(bundled)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&staging)?;
    io::copy(&mut source, &mut file)?;
    file.set_permissions(Permissions::from_mode(0o755))?;
    file.sync_all()?;
    fs::rename(staging, node)?;
    Ok(())
}

fn install_node_alias(canonical: &Path, bin: &Path) -> io::Result<()> {
    let node = bin.join("node");
    let installed = fs::metadata(canonical)?;
    if let Some(alias) = node_metadata(&node)?
        && alias.dev() == installed.dev()
        && alias.ino() == installed.ino()
    {
        return Ok(());
    }

    let staging = bin.join(NODE_STAGING_NAME);
    remove_file_if_present(&staging)?;
    fs::hard_link(canonical, &staging)?;
    fs::rename(staging, node)
}

fn node_metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata)),
        Ok(_) => Err(Error::other(format!(
            "expected a regular Node.js executable at {}",
            path.display()
        ))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn binaries_match(left: &Path, right: &Path) -> io::Result<bool> {
    let left = File::open(left)?;
    let right = File::open(right)?;
    if left.metadata()?.len() != right.metadata()?.len() {
        return Ok(false);
    }
    let mut left = BufReader::with_capacity(64 * 1024, left);
    let mut right = BufReader::with_capacity(64 * 1024, right);
    loop {
        let left_bytes = left.fill_buf()?;
        let right_bytes = right.fill_buf()?;
        let len = left_bytes.len().min(right_bytes.len());
        if len == 0 {
            return Ok(left_bytes.is_empty() && right_bytes.is_empty());
        }
        if left_bytes[..len] != right_bytes[..len] {
            return Ok(false);
        }
        left.consume(len);
        right.consume(len);
    }
}

fn remove_file_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Error::new(
            error.kind(),
            format!("removing {}: {error}", path.display()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new(name: &str) -> Self {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = env::temp_dir().join(format!(
                "chimera-start-{name}-{timestamp}-{}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn lock_is_exclusive_across_exec_and_released_after_exit() {
        let directory = TestDirectory::new("lock");
        let lock = lock_state(&directory.0).unwrap();
        inherit_lock(&lock).unwrap();
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        drop(lock);
        let result = lock_state(&directory.0);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(result.unwrap_err().kind(), ErrorKind::WouldBlock);
        assert!(lock_state(&directory.0).is_ok());
    }

    #[test]
    fn node_binary_is_reused_and_refreshed_without_following_symlinks() {
        let directory = TestDirectory::new("node");
        let bundled = directory.0.join("bundled");
        let bin = directory.0.join("bin");
        fs::create_dir(&bin).unwrap();
        let target = bin.join("node");
        let staging = bin.join(NODE_STAGING_NAME);
        fs::write(&bundled, b"first").unwrap();
        fs::write(&staging, b"interrupted copy").unwrap();
        install_binary(&bundled, &bin).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"first");
        assert!(!staging.exists());
        let metadata = fs::metadata(&target).unwrap();
        assert_eq!(metadata.mode() & 0o777, 0o755);
        install_binary(&bundled, &bin).unwrap();
        assert_eq!(fs::metadata(&target).unwrap().ino(), metadata.ino());
        fs::write(&bundled, b"newer").unwrap();
        install_binary(&bundled, &bin).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"newer");

        fs::remove_file(&target).unwrap();
        let user_file = directory.0.join("user-file");
        fs::write(&user_file, b"untouched").unwrap();
        symlink(&user_file, &target).unwrap();
        assert!(install_binary(&bundled, &bin).is_err());
        assert_eq!(fs::read(&user_file).unwrap(), b"untouched");
    }

    #[test]
    fn runtime_layout_updates_both_paths_with_one_copy() {
        let directory = TestDirectory::new("runtime-layout");
        let packaged = directory.0.join("packaged");
        let packaged_bin = packaged.join("node24/bin");
        let root = directory.0.join("runner");
        fs::create_dir_all(&packaged_bin).unwrap();
        fs::create_dir(&root).unwrap();
        let bundled = packaged_bin.join("node");
        let arch = if env::consts::ARCH == "x86_64" {
            "x64"
        } else {
            "arm64"
        };
        let node20 = root.join(format!("externals/node20-linux-{arch}/bin/node"));
        let node24 = root.join(format!("externals/node24-linux-{arch}/bin/node"));

        for content in [b"first", b"newer"] {
            fs::write(&bundled, content).unwrap();
            install_node(&packaged, &root).unwrap();
            assert_eq!(fs::read(&node20).unwrap(), content);
            assert_eq!(fs::read(&node24).unwrap(), content);
            assert_eq!(
                fs::metadata(&node20).unwrap().ino(),
                fs::metadata(&node24).unwrap().ino()
            );
        }
    }

    #[test]
    fn registration_admits_single_safe_names_and_detects_existing_config_entries() {
        for (name, safe) in [
            ("runner 1", true),
            ("", false),
            ("../runner", false),
            ("..", false),
            ("name\nnew line", false),
        ] {
            let args = [
                OsString::from("register"),
                OsString::from(format!("--name={name}")),
            ];
            assert_eq!(registration_name(&args).is_ok(), safe, "{name:?}");
        }
        let status = b"Registered runners:\n  name: one: configured\n  Two: missing credentials\n";
        assert!(is_configured(status, "name: one"));
        assert!(is_configured(status, "two"));
        assert!(!is_configured(status, "name"));
    }
}
