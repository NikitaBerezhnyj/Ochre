//! Local connection between the running app and the CLI and MCP server.
//!
//! The app listens on a random port of 127.0.0.1 and writes the port and a token into a
//! discovery file. A client sends one line of JSON per connection and reads one line back.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ochre_core::{Command, Error, Project};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Discovery {
    port: u16,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct Request {
    token: String,
    file: PathBuf,
    /// Applied as one step; none only reads the project.
    commands: Vec<Command>,
}

#[derive(Serialize, Deserialize)]
enum Reply {
    /// The project after the commands.
    Open(Box<Project>),
    NotOpen,
    Refused,
    Failed(String),
}

/// Longer than any sensible batch of commands.
const LIMIT: u64 = 64 << 20;
const PATIENCE: Duration = Duration::from_secs(10);

/// Where the running apps say how to reach them.
pub fn folder() -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).map(PathBuf::from);
    let data = if cfg!(windows) {
        set("LOCALAPPDATA")
    } else {
        set("XDG_DATA_HOME").or_else(|| set("HOME").map(|home| home.join(".local/share")))
    };
    data.map(|data| data.join("Ochre"))
}

/// Whether two paths lead to one file, however they are written.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| {
        std::fs::canonicalize(path)
            .or_else(|_| std::path::absolute(path))
            .unwrap_or_else(|_| path.to_owned())
    };
    real(a) == real(b)
}

/// Serves an open project until the process ends and returns the discovery file, which is
/// to be removed then.
///
/// `handler` gets the file a client means and the commands for it. It returns `None` if that
/// is not the open file, and otherwise the project after applying them.
pub fn serve(
    folder: &Path,
    handler: impl Fn(&Path, &[Command]) -> Option<Result<Project, Error>> + Send + Sync + 'static,
) -> Result<PathBuf, Error> {
    let failed = |e: io::Error| Error::new(format!("cannot start the link: {e}"));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?;
    let port = listener.local_addr().map_err(failed)?.port();
    let mut random = [0; 32];
    getrandom::fill(&mut random).map_err(|e| Error::new(format!("cannot start the link: {e}")))?;
    let token: String = random.iter().map(|byte| format!("{byte:02x}")).collect();

    std::fs::create_dir_all(folder).map_err(failed)?;
    // One file per port, so that a second window does not hide the first.
    let file = folder.join(format!("link-{port}.json"));
    let partial = file.with_extension("tmp");
    let discovery = Discovery {
        port,
        token: token.clone(),
    };
    write_private(&partial, &line(&discovery))
        .and_then(|()| std::fs::rename(&partial, &file))
        .map_err(failed)?;

    let shared = Arc::new((token, handler));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let shared = shared.clone();
            std::thread::spawn(move || {
                let (token, handler) = &*shared;
                // A client that has gone away has nobody to tell.
                let _ = answer(stream, token, handler);
            });
        }
    });
    Ok(file)
}

/// The token in the file lets its reader change the project, so only the owner gets it.
fn write_private(file: &Path, content: &str) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file)?.write_all(content.as_bytes())
}

fn answer(
    mut stream: TcpStream,
    token: &str,
    handler: &impl Fn(&Path, &[Command]) -> Option<Result<Project, Error>>,
) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let request: Request = receive(&stream)?;
    let reply = if request.token != token {
        Reply::Refused
    } else {
        match handler(&request.file, &request.commands) {
            None => Reply::NotOpen,
            Some(Ok(project)) => Reply::Open(Box::new(project)),
            Some(Err(error)) => Reply::Failed(error.to_string()),
        }
    };
    stream.write_all(line(&reply).as_bytes())
}

/// Applies the commands to `file` in the app that has it open and returns the project as it
/// is there, which without commands just reads it. `None` means no app has the file open.
///
/// An app that is reached but does not answer properly is an error: it may hold changes that
/// editing the file would lose.
pub fn send(folder: &Path, file: &Path, commands: &[Command]) -> Result<Option<Project>, Error> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Ok(None);
    };
    let file =
        std::path::absolute(file).map_err(|e| Error::new(format!("not a usable path: {e}")))?;
    for found in entries.flatten().map(|entry| entry.path()) {
        if found
            .extension()
            .is_none_or(|extension| extension != "json")
        {
            continue;
        }
        let Some(discovery) = std::fs::read_to_string(&found)
            .ok()
            .and_then(|text| serde_json::from_str::<Discovery>(&text).ok())
        else {
            continue;
        };
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, discovery.port));
        // Windows takes seconds to give up on a closed port by itself.
        let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_millis(500)) else {
            // Left behind by an app that did not exit normally.
            let _ = std::fs::remove_file(&found);
            continue;
        };
        let request = Request {
            token: discovery.token,
            file: file.clone(),
            commands: commands.to_vec(),
        };
        let unclear = |what: String| {
            Error::new(format!(
                "{what}; look at the Ochre window, or delete {} if Ochre is not running",
                found.display()
            ))
        };
        match ask(stream, &request) {
            Ok(Reply::Open(project)) => return Ok(Some(*project)),
            Ok(Reply::NotOpen) => {}
            Ok(Reply::Failed(message)) => return Err(Error::new(message)),
            Ok(Reply::Refused) => return Err(unclear("Ochre refused the token".to_owned())),
            Err(e) => return Err(unclear(format!("Ochre did not answer: {e}"))),
        }
    }
    Ok(None)
}

fn ask(mut stream: TcpStream, request: &Request) -> io::Result<Reply> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.write_all(line(request).as_bytes())?;
    receive(&stream)
}

fn line(message: &impl Serialize) -> String {
    let mut text = serde_json::to_string(message).expect("messages have only string keys");
    text.push('\n');
    text
}

fn receive<T: for<'a> Deserialize<'a>>(stream: &TcpStream) -> io::Result<T> {
    let mut text = String::new();
    BufReader::new(stream.take(LIMIT)).read_line(&mut text)?;
    Ok(serde_json::from_str(&text)?)
}
