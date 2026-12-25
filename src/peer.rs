use std::env;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

/// Events written by `peer.mjs`, one JSON object per line.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Event {
    Ready(RoomInfo),
    Room(RoomInfo),
    Peers {
        #[serde(default)]
        peers: Vec<PeerInfo>,
    },
    Tunnels {
        #[serde(default)]
        tunnels: Vec<TunnelInfo>,
    },
    Response {
        id: String,
        ok: bool,
        #[serde(default)]
        message: String,
        #[serde(default)]
        stdout: String,
        #[serde(default)]
        stderr: String,
        #[serde(default)]
        servers: Option<Vec<String>>,
    },
    Chat {
        from: String,
        text: String,
    },
    Log {
        level: String,
        text: String,
    },
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomInfo {
    #[serde(default)]
    pub room: String,
    #[serde(default)]
    pub room_id: String,
    #[serde(default)]
    pub self_id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PeerInfo {
    pub id: String,
    pub short: String,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelInfo {
    pub port: u16,
    pub peer: String,
    pub server_id: String,
}

/// A running `peer.mjs` process. Requests go to its stdin; events arrive on
/// the channel given to `spawn`.
pub struct PeerProcess {
    child: Child,
    stdin: ChildStdin,
}

impl PeerProcess {
    /// Starts the peer. `STUIP_PEER_CMD` (default `node`) and `STUIP_PEER_SCRIPT`
    /// (default `peer.mjs`, relative to the working directory) can override the
    /// runtime and the script.
    pub fn spawn(room: &str, name: Option<&str>, events: Sender<Event>) -> io::Result<Self> {
        let program = env::var("STUIP_PEER_CMD").unwrap_or_else(|_| "node".into());
        let script = env::var("STUIP_PEER_SCRIPT").unwrap_or_else(|_| "peer.mjs".into());

        let mut command = Command::new(program);
        command.arg(script).arg(room);
        if let Some(name) = name {
            command.arg(name);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        let stdin = child.stdin.take().ok_or_else(|| io::Error::other("no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| io::Error::other("no stdout"))?;
        let stderr = child.stderr.take().ok_or_else(|| io::Error::other("no stderr"))?;

        let out_tx = events.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                let event = serde_json::from_str::<Event>(&line).unwrap_or_else(|_| Event::Log {
                    level: "error".into(),
                    text: format!("unreadable peer output: {line}"),
                });
                if out_tx.send(event).is_err() {
                    break;
                }
            }
        });

        thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                if events
                    .send(Event::Log {
                        level: "error".into(),
                        text: line,
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        Ok(Self { child, stdin })
    }

    pub fn request(&mut self, value: &Value) -> io::Result<()> {
        writeln!(self.stdin, "{value}")?;
        self.stdin.flush()
    }

    /// Asks the peer to leave the swarm, then waits briefly before killing it.
    pub fn shutdown(mut self) {
        let _ = self.request(&serde_json::json!({ "cmd": "quit" }));
        for _ in 0..30 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
