use super::{Config, invalid, valid_name};
use crate::errors::failure;
use lapis_app_protocol::content::{ContentError, ContentErrorCode};
use rustix::{
    fs::{self as unix, AtFlags, Mode, OFlags},
    io::Errno,
    process::geteuid,
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const FILE: &str = "contexts.json";
const LOCK: &str = "contexts.lock";
const MAX_BYTES: usize = 64 * 1024;
const PRIVATE: Mode = Mode::RUSR.union(Mode::WUSR);
const LOCAL_FILE: OFlags = OFlags::NOFOLLOW
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

fn directory() -> Option<PathBuf> {
    absolute_env("XDG_CONFIG_HOME")
        .or_else(|| absolute_env("HOME").map(|path| path.join(".config")))
        .map(|config| config.join("lapis"))
}

fn absolute_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn unavailable() -> ContentError {
    ContentError {
        message:
            "Cannot access CLI context storage. Check the configuration directory and permissions."
                .into(),
        ..failure(ContentErrorCode::Unavailable)
    }
}

fn invalid_config() -> ContentError {
    invalid(
        "Invalid CLI contexts file. Fix the configuration or use --target to select a host explicitly.",
    )
}

fn open_dir(path: &Path) -> Result<Option<File>, ContentError> {
    let fd = match unix::open(
        path,
        LOCAL_FILE | OFlags::DIRECTORY | OFlags::RDONLY,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(_) => return Err(unavailable()),
    };
    let dir = File::from(fd);
    let metadata = dir.metadata().map_err(|_| unavailable())?;
    if metadata.uid() != geteuid().as_raw() || metadata.mode() & 0o022 != 0 {
        return Err(unavailable());
    }
    Ok(Some(dir))
}

pub(super) fn read() -> Result<Config, ContentError> {
    let Some(path) = directory() else {
        return Ok(Config::default());
    };
    match open_dir(&path)? {
        Some(dir) => read_config(&dir),
        None => Ok(Config::default()),
    }
}

fn private(file: &File) -> bool {
    file.metadata().is_ok_and(|metadata| {
        metadata.is_file() && metadata.uid() == geteuid().as_raw() && metadata.mode() & 0o077 == 0
    })
}

fn read_config(dir: &File) -> Result<Config, ContentError> {
    let fd = match unix::openat(dir, FILE, LOCAL_FILE | OFlags::RDONLY, Mode::empty()) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(Config::default()),
        Err(_) => return Err(unavailable()),
    };
    let file = File::from(fd);
    if !private(&file) {
        return Err(unavailable());
    }
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| unavailable())?;
    if bytes.len() > MAX_BYTES {
        return Err(invalid_config());
    }
    let mut config: Config = serde_json::from_slice(&bytes).map_err(|_| invalid_config())?;
    if config.version != 1
        || config
            .active
            .as_ref()
            .is_some_and(|name| !config.contexts.contains_key(name))
        || config
            .contexts
            .iter_mut()
            .any(|(name, context)| !valid_name(name) || context.validate().is_err())
    {
        return Err(invalid_config());
    }
    Ok(config)
}

pub(super) fn update(
    edit: impl FnOnce(&mut Config) -> Result<(), ContentError>,
) -> Result<(), ContentError> {
    let path = directory()
        .ok_or_else(|| invalid("Set an absolute XDG_CONFIG_HOME to save CLI contexts."))?;
    let dir = match open_dir(&path)? {
        Some(dir) => dir,
        None => {
            let parent = path.parent().ok_or_else(unavailable)?;
            fs::create_dir_all(parent).map_err(|_| unavailable())?;
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(unavailable()),
            }
            open_dir(&path)?.ok_or_else(unavailable)?
        }
    };
    let _lock = lock(&dir)?;
    let mut config = read_config(&dir)?;
    edit(&mut config)?;
    let data = serde_json::to_vec(&config).map_err(|_| invalid_config())?;
    if data.len() >= MAX_BYTES {
        return Err(invalid(
            "CLI context storage is full. Remove an unused context.",
        ));
    }
    write_config(&dir, &data).map_err(|_| unavailable())
}

fn lock(dir: &File) -> Result<File, ContentError> {
    let flags = LOCAL_FILE | OFlags::RDWR;
    let fd = match unix::openat(dir, LOCK, flags | OFlags::CREATE | OFlags::EXCL, PRIVATE) {
        Ok(fd) => fd,
        Err(Errno::EXIST) => {
            unix::openat(dir, LOCK, flags, Mode::empty()).map_err(|_| unavailable())?
        }
        Err(_) => return Err(unavailable()),
    };
    let lock = File::from(fd);
    if !private(&lock) {
        return Err(unavailable());
    }
    lock.lock().map_err(|_| unavailable())?;
    Ok(lock)
}

fn write_config(dir: &File, data: &[u8]) -> io::Result<()> {
    let temporary = format!(".contexts-{}", Uuid::new_v4());
    let mut file = File::from(unix::openat(
        dir,
        temporary.as_str(),
        LOCAL_FILE | OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL,
        PRIVATE,
    )?);
    let result = (|| {
        file.write_all(data)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        unix::renameat(dir, temporary.as_str(), dir, FILE)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = unix::unlinkat(dir, temporary.as_str(), AtFlags::empty());
    }
    result
}
