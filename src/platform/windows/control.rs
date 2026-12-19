//! The control channel on Windows: a named pipe. By default only its creator
//! (and administrators) may write to it, and it refuses remote clients.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use ::windows::Win32::Foundation::ERROR_NO_DATA;
use anyhow::Context;
use futures::Stream;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tracing::info;

/// Pipe names are machine-wide, so each user gets their own.
pub fn path() -> PathBuf {
    let user = std::env::var("USERNAME").unwrap_or_default();
    PathBuf::from(format!(r"\\.\pipe\deskferry-{user}"))
}

/// A named pipe has one instance per client: the next one is made the moment
/// one connects, so there is always one waiting.
pub fn listen(path: PathBuf) -> anyhow::Result<impl Stream<Item = io::Result<NamedPipeServer>> + Send> {
    let name: OsString = path.clone().into_os_string();
    // `first_pipe_instance` fails if anything else already owns the name, so
    // another program cannot sit on it and collect commands or invites.
    let first = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&name)
        .with_context(|| format!("cannot listen on {} (is deskferry already running?)", path.display()))?;
    info!(path = %path.display(), "control pipe ready");
    Ok(futures::stream::try_unfold(first, move |mut waiting| {
        let name = name.clone();
        async move {
            // A client that connected and hung up before we got to it fails
            // only its own instance: replace that one and keep listening.
            while let Err(e) = waiting.connect().await {
                if e.raw_os_error() != Some(ERROR_NO_DATA.0 as i32) {
                    return Err(e);
                }
                waiting = instance(&name)?;
            }
            Ok(Some((waiting, instance(&name)?)))
        }
    }))
}

fn instance(name: &OsString) -> io::Result<NamedPipeServer> {
    ServerOptions::new().reject_remote_clients(true).create(name)
}

pub fn connect(path: &Path) -> io::Result<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_user_has_a_pipe_of_their_own() {
        let user = std::env::var("USERNAME").unwrap_or_default();
        assert_eq!(path(), PathBuf::from(format!(r"\\.\pipe\deskferry-{user}")));
    }
}
