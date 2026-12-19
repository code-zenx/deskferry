//! What macOS and Linux do the same way: files under `$HOME`, the control
//! socket, and the network interfaces.

use std::io;
use std::net::Ipv4Addr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::Context;
use futures::Stream;
use tokio::net::{UnixListener, UnixStream};
use tracing::info;

pub fn config_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME is not set")).join(".config/deskferry")
}

pub fn status_path() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache/deskferry/status")
}

/// Made 0600 from the start, so the key is never readable by others, not even
/// for a moment. `set_permissions` covers a file that was already there.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)
}

pub fn control_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) => PathBuf::from(dir).join("deskferry.sock"),
        None => status_path().with_file_name("deskferry.sock"),
    }
}

/// Only this user can reach the socket: it is made mode 0600.
pub fn control_listen(path: PathBuf) -> anyhow::Result<impl Stream<Item = io::Result<UnixStream>> + Send> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // A daemon that died without cleaning up leaves the file behind; binding
    // over it would fail forever.
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).with_context(|| format!("cannot listen on {}", path.display()))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    info!(path = %path.display(), "control socket ready");
    Ok(futures::stream::try_unfold(listener, |listener| async move {
        let (stream, _) = listener.accept().await?;
        Ok(Some((stream, listener)))
    }))
}

pub fn control_connect(path: &Path) -> io::Result<std::os::unix::net::UnixStream> {
    std::os::unix::net::UnixStream::connect(path)
}

/// Every IPv4 address this machine has, LAN first, Tailscale's 100.64/10 and
/// the like after. ponytail: no IPv6; add it when a peer has only that.
pub fn local_ipv4s() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    // SAFETY: getifaddrs hands back a list we only read, then free once.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return out;
        }
        let mut at = list;
        while !at.is_null() {
            let ifa = &*at;
            let up = ifa.ifa_flags & libc::IFF_UP as u32 != 0;
            let loopback = ifa.ifa_flags & libc::IFF_LOOPBACK as u32 != 0;
            if up && !loopback && !ifa.ifa_addr.is_null() && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET {
                let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                if !ip.is_link_local() && !out.contains(&ip) {
                    out.push(ip);
                }
            }
            at = ifa.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    out.sort_by_key(|ip| !ip.is_private());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_file_is_only_ever_this_users() {
        let path = std::env::temp_dir().join(format!("deskferry-private-{}", std::process::id()));
        std::fs::write(&path, b"old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, b"key").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode, std::fs::read(&path).unwrap()), (0o600, b"key".to_vec()));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_socket_lives_in_the_runtime_dir() {
        // Read the variable rather than set it: tests run in parallel.
        match std::env::var_os("XDG_RUNTIME_DIR") {
            Some(dir) => assert_eq!(control_path(), PathBuf::from(dir).join("deskferry.sock")),
            None => assert!(control_path().ends_with(".cache/deskferry/deskferry.sock"), "{}", control_path().display()),
        }
    }
}
