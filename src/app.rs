use std::collections::HashMap;

use crossterm::event::KeyCode;
use serde_json::{json, Value};

use crate::peer::{Event, PeerInfo, RoomInfo, TunnelInfo};

/// The three bordered blocks of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Commands = 0,
    Server = 1,
    User = 2,
}

/// Blocks: hjkl moves between blocks. Inside: j/k move through a block's items.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Blocks,
    Inside,
}

/// Commands that can be run from the command block.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Peers,
    Tunnels,
    List,
    Status,
    Start,
    Stop,
    Restart,
    Delete,
    Create,
    Config,
    Command,
    Tunnel,
    Untunnel,
    Quit,
}

/// One question a command asks before it runs.
#[derive(Clone, Copy)]
pub enum Step {
    Peer,
    Server,
    /// A server of the peer, or a port typed by hand (no server needed).
    TargetPort,
    Template,
    Tunnel,
    Text {
        label: &'static str,
        prefill: &'static str,
    },
}

pub struct CommandSpec {
    pub cmd: Cmd,
    pub name: &'static str,
    pub help: &'static str,
    pub steps: &'static [Step],
}

const TEMPLATES: &[(&str, &str)] = &[
    ("minecraft", "Vanilla 1.21.1"),
    ("minecraft120", "Vanilla 1.20.1"),
    ("minecraft121", "Vanilla 1.21.1"),
    ("forge", "Forge 1.21.1"),
    ("forge120", "Forge 1.20.1"),
    ("forge121", "Forge 1.21.1"),
];

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec { cmd: Cmd::Peers, name: "/peers", help: "Peers conectados", steps: &[] },
    CommandSpec { cmd: Cmd::Tunnels, name: "/tunnels", help: "Túneles activos", steps: &[] },
    CommandSpec { cmd: Cmd::List, name: "/list", help: "Servidores de un peer", steps: &[Step::Peer] },
    CommandSpec { cmd: Cmd::Status, name: "/status", help: "Estado de un servidor", steps: &[Step::Peer, Step::Server] },
    CommandSpec { cmd: Cmd::Start, name: "/start", help: "Iniciar servidor", steps: &[Step::Peer, Step::Server] },
    CommandSpec { cmd: Cmd::Stop, name: "/stop", help: "Detener servidor", steps: &[Step::Peer, Step::Server] },
    CommandSpec { cmd: Cmd::Restart, name: "/restart", help: "Reiniciar servidor", steps: &[Step::Peer, Step::Server] },
    CommandSpec { cmd: Cmd::Delete, name: "/delete", help: "Borrar servidor", steps: &[Step::Peer, Step::Server] },
    CommandSpec {
        cmd: Cmd::Create,
        name: "/create",
        help: "Crear servidor",
        steps: &[
            Step::Peer,
            Step::Text { label: "nombre del servidor", prefill: "" },
            Step::Template,
        ],
    },
    CommandSpec {
        cmd: Cmd::Config,
        name: "/config",
        help: "Cambiar propiedad",
        steps: &[
            Step::Peer,
            Step::Server,
            Step::Text { label: "clave", prefill: "" },
            Step::Text { label: "valor", prefill: "" },
        ],
    },
    CommandSpec {
        cmd: Cmd::Command,
        name: "/command",
        help: "Enviar comando a la consola",
        steps: &[
            Step::Peer,
            Step::Server,
            Step::Text { label: "comando de Minecraft", prefill: "" },
        ],
    },
    CommandSpec {
        cmd: Cmd::Tunnel,
        name: "/tunnel",
        help: "Abrir túnel local",
        steps: &[
            Step::Peer,
            Step::TargetPort,
            Step::Text { label: "puerto local", prefill: "25565" },
        ],
    },
    CommandSpec { cmd: Cmd::Untunnel, name: "/untunnel", help: "Cerrar túnel", steps: &[Step::Tunnel] },
    CommandSpec { cmd: Cmd::Quit, name: "/quit", help: "Salir", steps: &[] },
];

/// Which screen the command block shows.
pub enum Screen {
    /// The list of commands.
    Commands,
    /// A command being filled in step by step. `cmd` indexes `COMMANDS`.
    Flow { cmd: usize, values: Vec<String> },
    /// Output of a finished command. `pending` is the request still running.
    Result {
        title: String,
        lines: Vec<String>,
        pending: Option<String>,
    },
}

/// Text typed in a single-line prompt.
#[derive(Default)]
pub struct TextInput {
    pub buffer: String,
    /// Byte index of the cursor inside `buffer`.
    pub cursor: usize,
}

impl TextInput {
    pub fn with(text: &str) -> Self {
        Self {
            buffer: text.to_string(),
            cursor: text.len(),
        }
    }

    pub fn column(&self) -> u16 {
        self.buffer[..self.cursor].chars().count() as u16
    }

    fn prev(&self) -> usize {
        self.buffer[..self.cursor]
            .char_indices()
            .last()
            .map_or(0, |(idx, _)| idx)
    }

    fn next(&self) -> usize {
        self.buffer[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    fn handle(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(c) => {
                self.buffer.insert(self.cursor, c);
                self.cursor += c.len_utf8();
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    let prev = self.prev();
                    self.buffer.drain(prev..self.cursor);
                    self.cursor = prev;
                }
            }
            KeyCode::Left => self.cursor = self.prev(),
            KeyCode::Right => self.cursor = self.next(),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.buffer.len(),
            _ => {}
        }
    }
}

/// A single-line prompt that is open over the screen.
pub enum Prompt {
    Search { pane: Pane, input: TextInput },
    Name(TextInput),
    Room(TextInput),
    FlowText { label: &'static str, input: TextInput },
}

/// One line of a block: what is shown and the value Enter acts on.
#[derive(Clone)]
pub struct Row {
    pub label: String,
    pub value: String,
}

pub struct App {
    pub focus: Pane,
    /// The right-column block that was focused last (Server or User).
    pub right: Pane,
    pub level: Level,
    pub sel: [usize; 3],
    pub queries: [Option<String>; 3],
    pub screen: Screen,
    pub prompt: Option<Prompt>,
    pub room: RoomInfo,
    pub peers: Vec<PeerInfo>,
    pub tunnels: Vec<TunnelInfo>,
    /// Server names per peer id, filled by SERVER_LIST.
    pub servers: HashMap<String, Vec<String>>,
    /// Request ids of background SERVER_LIST calls, mapped to their peer id.
    pub loading: HashMap<String, String>,
    /// Requests waiting to be written to the peer process.
    pub outbox: Vec<Value>,
    pub status: String,
    pub quit: bool,
    next_id: u64,
}

fn index(pane: Pane) -> usize {
    pane as usize
}

/// Removes ANSI colour sequences emitted by the Minecraft manager scripts.
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

fn result_lines(ok: bool, message: &str, stdout: &str, stderr: &str) -> Vec<String> {
    let mut lines = vec![format!("{} {}", if ok { "✔" } else { "✖" }, message)];
    lines.extend(strip_ansi(stdout).lines().map(str::to_string));
    if !stderr.trim().is_empty() {
        lines.push("— stderr —".into());
        lines.extend(strip_ansi(stderr).lines().map(str::to_string));
    }
    lines
}

fn peer_label(peer: &PeerInfo) -> String {
    format!(
        "{} · {} · {}",
        peer.alias.as_deref().unwrap_or("-"),
        peer.name.as_deref().unwrap_or("sin nombre"),
        peer.short
    )
}

impl App {
    pub fn new() -> Self {
        Self {
            focus: Pane::Commands,
            right: Pane::Server,
            level: Level::Blocks,
            sel: [0; 3],
            queries: [None, None, None],
            screen: Screen::Commands,
            prompt: None,
            room: RoomInfo::default(),
            peers: Vec::new(),
            tunnels: Vec::new(),
            servers: HashMap::new(),
            loading: HashMap::new(),
            outbox: Vec::new(),
            status: "Enter entrar · hjkl mover · q salir".into(),
            quit: false,
            next_id: 1,
        }
    }

    // ---------- events from the peer process ----------

    pub fn on_event(&mut self, event: Event) {
        match event {
            Event::Ready(room) | Event::Room(room) => self.room = room,
            Event::Peers { peers } => {
                self.servers
                    .retain(|id, _| peers.iter().any(|peer| &peer.id == id));
                self.peers = peers;
            }
            Event::Tunnels { tunnels } => self.tunnels = tunnels,
            Event::Chat { from, text } => self.status = format!("{from}: {text}"),
            Event::Log { level, text } => {
                if level == "error" {
                    self.status = format!("error: {text}");
                }
            }
            Event::Response {
                id,
                ok,
                message,
                stdout,
                stderr,
                servers,
            } => self.on_response(id, ok, message, stdout, stderr, servers),
        }
    }

    fn on_response(
        &mut self,
        id: String,
        ok: bool,
        message: String,
        stdout: String,
        stderr: String,
        servers: Option<Vec<String>>,
    ) {
        if let Some(peer) = self.loading.remove(&id) {
            self.servers.insert(peer, servers.unwrap_or_default());
        }

        if let Screen::Result { lines, pending, .. } = &mut self.screen {
            if pending.as_deref() == Some(id.as_str()) {
                *pending = None;
                *lines = result_lines(ok, &message, &stdout, &stderr);
                return;
            }
        }
        self.status = message;
    }

    // ---------- keys ----------

    pub fn on_key(&mut self, code: KeyCode, ctrl_c: bool) {
        if ctrl_c {
            self.quit = true;
            return;
        }
        if self.prompt.is_some() {
            self.on_prompt_key(code);
        } else {
            match self.level {
                Level::Blocks => self.on_blocks_key(code),
                Level::Inside => self.on_inside_key(code),
            }
        }
        self.ensure_server_lists();
    }

    fn on_blocks_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('h') | KeyCode::Left => self.focus = Pane::Commands,
            KeyCode::Char('l') | KeyCode::Right => {
                if self.focus == Pane::Commands {
                    self.focus = self.right;
                }
            }
            KeyCode::Char('j') | KeyCode::Down => match self.focus {
                Pane::Commands => self.focus = self.right,
                Pane::Server => self.focus = self.set_right(Pane::User),
                Pane::User => {}
            },
            KeyCode::Char('k') | KeyCode::Up => match self.focus {
                Pane::Commands => self.focus = self.right,
                Pane::User => self.focus = self.set_right(Pane::Server),
                Pane::Server => {}
            },
            KeyCode::Enter => self.level = Level::Inside,
            KeyCode::Char('q') => self.quit = true,
            _ => {}
        }
    }

    fn set_right(&mut self, pane: Pane) -> Pane {
        self.right = pane;
        pane
    }

    fn on_inside_key(&mut self, code: KeyCode) {
        let pane = self.focus;
        match code {
            KeyCode::Esc => self.escape(),
            KeyCode::Char('j') | KeyCode::Down => self.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1),
            KeyCode::Char('g') => self.sel[index(pane)] = 0,
            KeyCode::Char('G') => {
                self.sel[index(pane)] = self.rows(pane).len().saturating_sub(1);
            }
            KeyCode::Char('/') => {
                self.prompt = Some(Prompt::Search {
                    pane,
                    input: TextInput::default(),
                });
            }
            KeyCode::Char('n') => self.jump_to_match(pane, true, false),
            KeyCode::Char('N') => self.jump_to_match(pane, false, false),
            KeyCode::Enter => self.activate(),
            _ => {}
        }
    }

    fn on_prompt_key(&mut self, code: KeyCode) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        match prompt {
            Prompt::Search { pane, mut input } => match code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    let query = input.buffer.trim().to_string();
                    self.queries[index(pane)] = (!query.is_empty()).then_some(query);
                    self.jump_to_match(pane, true, true);
                }
                other => {
                    input.handle(other);
                    self.prompt = Some(Prompt::Search { pane, input });
                }
            },
            Prompt::Name(mut input) => match code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    let name = input.buffer.trim().to_string();
                    if !name.is_empty() {
                        self.send(json!({ "cmd": "rename", "name": name }));
                    }
                }
                other => {
                    input.handle(other);
                    self.prompt = Some(Prompt::Name(input));
                }
            },
            Prompt::Room(mut input) => match code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    let room = input.buffer.trim().to_string();
                    if !room.is_empty() {
                        self.send(json!({ "cmd": "join", "room": room }));
                    }
                }
                other => {
                    input.handle(other);
                    self.prompt = Some(Prompt::Room(input));
                }
            },
            Prompt::FlowText { label, mut input } => match code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    let value = input.buffer.trim().to_string();
                    if value.is_empty() {
                        self.prompt = Some(Prompt::FlowText { label, input });
                    } else {
                        let value = self.step_value(value);
                        self.push_value(value);
                    }
                }
                other => {
                    input.handle(other);
                    self.prompt = Some(Prompt::FlowText { label, input });
                }
            },
        }
    }

    /// Esc steps back one level: clears a search, removes the last chosen
    /// argument, returns to the command list, and finally to block selection.
    fn escape(&mut self) {
        let pane = self.focus;
        if self.queries[index(pane)].is_some() {
            self.queries[index(pane)] = None;
            return;
        }
        if pane != Pane::Commands || matches!(self.screen, Screen::Commands) {
            self.level = Level::Blocks;
            return;
        }

        let popped = match &mut self.screen {
            Screen::Flow { values, .. } if !values.is_empty() => {
                values.pop();
                true
            }
            _ => false,
        };
        if !popped {
            self.screen = Screen::Commands;
        }
        self.reset_command_view();
    }

    fn reset_command_view(&mut self) {
        self.sel[index(Pane::Commands)] = 0;
        self.queries[index(Pane::Commands)] = None;
    }

    fn move_selection(&mut self, delta: isize) {
        let pane = self.focus;
        let len = self.rows(pane).len();
        if len == 0 {
            return;
        }
        let current = self.sel[index(pane)] as isize;
        self.sel[index(pane)] = (current + delta).clamp(0, len as isize - 1) as usize;
    }

    fn jump_to_match(&mut self, pane: Pane, forward: bool, include_current: bool) {
        let Some(query) = self.queries[index(pane)].clone() else {
            return;
        };
        let rows = self.rows(pane);
        let n = rows.len();
        if n == 0 {
            return;
        }
        let needle = query.to_lowercase();
        let current = self.sel[index(pane)];
        let start = if include_current { 0 } else { 1 };
        for step in start..start + n {
            let idx = if forward {
                (current + step) % n
            } else {
                (current + n - step % n) % n
            };
            if rows[idx].label.to_lowercase().contains(&needle) {
                self.sel[index(pane)] = idx;
                return;
            }
        }
    }

    /// Enter on the selected item of the focused block.
    fn activate(&mut self) {
        let pane = self.focus;
        let Some(row) = self.rows(pane).get(self.sel[index(pane)]).cloned() else {
            return;
        };

        match pane {
            Pane::Commands => match self.screen {
                Screen::Commands => {
                    if let Ok(idx) = row.value.parse::<usize>() {
                        self.open_command(idx);
                    }
                }
                Screen::Flow { .. } => self.activate_step(row),
                Screen::Result { .. } => {}
            },
            Pane::Server => {
                if row.value == "room" {
                    self.prompt = Some(Prompt::Room(TextInput::with(&self.room.room)));
                }
            }
            Pane::User => {
                if row.value == "name" {
                    self.prompt = Some(Prompt::Name(TextInput::with(&self.room.name)));
                }
            }
        }
    }

    fn open_command(&mut self, idx: usize) {
        self.reset_command_view();
        if COMMANDS[idx].steps.is_empty() {
            self.run_command(idx, Vec::new());
        } else {
            self.screen = Screen::Flow {
                cmd: idx,
                values: Vec::new(),
            };
        }
    }

    fn activate_step(&mut self, row: Row) {
        let Screen::Flow { cmd, values } = &self.screen else {
            return;
        };
        let Some(step) = COMMANDS[*cmd].steps.get(values.len()).copied() else {
            return;
        };
        match step {
            Step::Text { label, prefill } => {
                self.prompt = Some(Prompt::FlowText {
                    label,
                    input: TextInput::with(prefill),
                });
            }
            Step::TargetPort if row.value == TYPED_PORT => {
                self.prompt = Some(Prompt::FlowText {
                    label: "puerto remoto",
                    input: TextInput::default(),
                });
            }
            _ => {
                if !row.value.is_empty() {
                    self.push_value(row.value);
                }
            }
        }
    }

    fn push_value(&mut self, value: String) {
        let finished = match &mut self.screen {
            Screen::Flow { cmd, values } => {
                values.push(value);
                (values.len() == COMMANDS[*cmd].steps.len()).then(|| (*cmd, values.clone()))
            }
            _ => None,
        };
        match finished {
            Some((cmd, values)) => self.run_command(cmd, values),
            None => self.reset_command_view(),
        }
    }

    // ---------- running commands ----------

    fn run_command(&mut self, idx: usize, values: Vec<String>) {
        let spec = &COMMANDS[idx];
        match spec.cmd {
            Cmd::Peers => {
                let lines = if self.peers.is_empty() {
                    vec!["No hay peers conectados".to_string()]
                } else {
                    self.peers.iter().map(peer_label).collect()
                };
                self.show_result(spec.name, lines, None);
            }
            Cmd::Tunnels => {
                let lines = if self.tunnels.is_empty() {
                    vec!["No hay túneles activos".to_string()]
                } else {
                    self.tunnels
                        .iter()
                        .map(|t| format!("localhost:{} → {}:{}", t.port, t.peer, t.server_id))
                        .collect()
                };
                self.show_result(spec.name, lines, None);
            }
            Cmd::Quit => self.quit = true,
            _ => {
                if let Some(request) = self.command_request(spec.cmd, &values) {
                    let peer = values.first().cloned().unwrap_or_default();
                    // Any action may change the server list, so drop the cache.
                    self.servers.remove(&peer);
                    let id = self.send(request);
                    if spec.cmd == Cmd::List {
                        self.loading.insert(id.clone(), peer);
                    }
                    self.show_result(spec.name, vec!["Ejecutando…".into()], Some(id));
                } else {
                    self.status = "Comando incompleto".into();
                }
            }
        }
    }

    fn show_result(&mut self, title: &str, lines: Vec<String>, pending: Option<String>) {
        self.screen = Screen::Result {
            title: title.to_string(),
            lines,
            pending,
        };
        self.reset_command_view();
    }

    fn command_request(&self, cmd: Cmd, values: &[String]) -> Option<Value> {
        let get = |i: usize| values.get(i).cloned();
        let action = |action: &str, peer: String, server: String, payload: Value| {
            json!({
                "cmd": "action",
                "peer": peer,
                "action": action,
                "serverId": server,
                "payload": payload,
            })
        };
        Some(match cmd {
            Cmd::List => action("SERVER_LIST", get(0)?, String::new(), json!({})),
            Cmd::Status => action("SERVER_STATUS", get(0)?, get(1)?, json!({})),
            Cmd::Start => action("SERVER_START", get(0)?, get(1)?, json!({})),
            Cmd::Stop => action("SERVER_STOP", get(0)?, get(1)?, json!({})),
            Cmd::Restart => action("SERVER_RESTART", get(0)?, get(1)?, json!({})),
            Cmd::Delete => action("SERVER_DELETE", get(0)?, get(1)?, json!({})),
            Cmd::Create => action("SERVER_CREATE", get(0)?, get(1)?, json!({ "template": get(2)? })),
            Cmd::Config => action(
                "SERVER_UPDATE_CONFIG",
                get(0)?,
                get(1)?,
                json!({ "key": get(2)?, "value": get(3)? }),
            ),
            Cmd::Command => action("SERVER_COMMAND", get(0)?, get(1)?, json!({ "command": get(2)? })),
            Cmd::Tunnel => {
                // values[1] is "s:<server>" or "p:<remote port>".
                let target = get(1)?;
                let mut request = json!({
                    "cmd": "tunnel",
                    "peer": get(0)?,
                    "port": get(2)?.parse::<u16>().ok()?,
                });
                if let Some(server) = target.strip_prefix("s:") {
                    request["serverId"] = Value::String(server.to_string());
                } else {
                    request["targetPort"] = json!(target.strip_prefix("p:")?.parse::<u16>().ok()?);
                }
                request
            }
            Cmd::Untunnel => json!({
                "cmd": "untunnel",
                "port": get(0)?.parse::<u16>().ok()?,
            }),
            Cmd::Peers | Cmd::Tunnels | Cmd::Quit => return None,
        })
    }

    /// Queues a request with a fresh id and returns that id.
    fn send(&mut self, mut request: Value) -> String {
        let id = format!("r{}", self.next_id);
        self.next_id += 1;
        request["id"] = Value::String(id.clone());
        self.outbox.push(request);
        id
    }

    /// Starts a SERVER_LIST for the peer when a server step needs it.
    fn ensure_server_lists(&mut self) {
        let wanted = match &self.screen {
            Screen::Flow { cmd, values } => match COMMANDS[*cmd].steps.get(values.len()) {
                Some(Step::Server) | Some(Step::TargetPort) => values.first().cloned(),
                _ => None,
            },
            _ => None,
        };
        let Some(peer) = wanted else {
            return;
        };
        let already_loading = self.loading.values().any(|p| p == &peer);
        if !self.servers.contains_key(&peer) && !already_loading {
            let id = self.send(json!({
                "cmd": "action",
                "peer": peer,
                "action": "SERVER_LIST",
                "payload": {},
            }));
            self.loading.insert(id, peer);
        }
    }

    // ---------- rows shown in each block ----------

    pub fn rows(&self, pane: Pane) -> Vec<Row> {
        match pane {
            Pane::Commands => match &self.screen {
                Screen::Commands => COMMANDS
                    .iter()
                    .enumerate()
                    .map(|(i, spec)| Row {
                        label: format!("{:<11} {}", spec.name, spec.help),
                        value: i.to_string(),
                    })
                    .collect(),
                Screen::Flow { cmd, values } => match COMMANDS[*cmd].steps.get(values.len()) {
                    Some(step) => self.step_rows(*step, values),
                    None => Vec::new(),
                },
                Screen::Result { lines, .. } => lines
                    .iter()
                    .map(|line| Row {
                        label: line.clone(),
                        value: String::new(),
                    })
                    .collect(),
            },
            Pane::Server => {
                let mut rows = vec![
                    Row {
                        label: format!("Sala: {}", self.room.room),
                        value: "room".into(),
                    },
                    Row {
                        label: format!("ID de sala: {}", self.room.room_id),
                        value: String::new(),
                    },
                    Row {
                        label: format!("Usuarios conectados: {}", self.peers.len() + 1),
                        value: String::new(),
                    },
                    Row {
                        label: format!("tú · {} · {}", self.room.name, short(&self.room.self_id)),
                        value: String::new(),
                    },
                ];
                rows.extend(self.peers.iter().map(|peer| Row {
                    label: peer_label(peer),
                    value: String::new(),
                }));
                rows
            }
            Pane::User => vec![
                Row {
                    label: format!("Nombre: {}", self.room.name),
                    value: "name".into(),
                },
                Row {
                    label: format!("ID: {}", self.room.self_id),
                    value: String::new(),
                },
                Row {
                    label: format!("Peer: {}", short(&self.room.self_id)),
                    value: String::new(),
                },
            ],
        }
    }

    fn step_rows(&self, step: Step, values: &[String]) -> Vec<Row> {
        match step {
            Step::Peer => {
                if self.peers.is_empty() {
                    return vec![Row {
                        label: "No hay peers conectados".into(),
                        value: String::new(),
                    }];
                }
                self.peers
                    .iter()
                    .map(|peer| Row {
                        label: peer_label(peer),
                        value: peer.id.clone(),
                    })
                    .collect()
            }
            Step::Server => {
                let peer = values.first().map(String::as_str).unwrap_or_default();
                match self.servers.get(peer) {
                    None => vec![Row {
                        label: "Cargando servidores…".into(),
                        value: String::new(),
                    }],
                    Some(list) if list.is_empty() => vec![Row {
                        label: "Este peer no tiene servidores".into(),
                        value: String::new(),
                    }],
                    Some(list) => list
                        .iter()
                        .map(|name| Row {
                            label: name.clone(),
                            value: name.clone(),
                        })
                        .collect(),
                }
            }
            Step::Template => TEMPLATES
                .iter()
                .map(|(alias, help)| Row {
                    label: format!("{alias:<14} {help}"),
                    value: alias.to_string(),
                })
                .collect(),
            Step::Tunnel => {
                if self.tunnels.is_empty() {
                    return vec![Row {
                        label: "No hay túneles activos".into(),
                        value: String::new(),
                    }];
                }
                self.tunnels
                    .iter()
                    .map(|t| Row {
                        label: format!("localhost:{} → {}:{}", t.port, t.peer, t.server_id),
                        value: t.port.to_string(),
                    })
                    .collect()
            }
            Step::TargetPort => {
                let peer = values.first().map(String::as_str).unwrap_or_default();
                let mut rows = vec![Row {
                    label: "Escribir puerto remoto (Enter)".into(),
                    value: TYPED_PORT.into(),
                }];
                match self.servers.get(peer) {
                    None => rows.push(Row {
                        label: "Cargando servidores…".into(),
                        value: String::new(),
                    }),
                    Some(list) => rows.extend(list.iter().map(|name| Row {
                        label: format!("servidor {name}"),
                        value: format!("s:{name}"),
                    })),
                }
                rows
            }
            Step::Text { label, .. } => vec![Row {
                label: format!("Escribir {label} (Enter)"),
                value: String::new(),
            }],
        }
    }

    /// Stores a typed value for the current step. A typed remote port is
    /// marked with `p:` so it cannot be confused with a server name.
    fn step_value(&self, value: String) -> String {
        match &self.screen {
            Screen::Flow { cmd, values } => match COMMANDS[*cmd].steps.get(values.len()) {
                Some(Step::TargetPort) => format!("p:{value}"),
                _ => value,
            },
            _ => value,
        }
    }
}

/// Value of the row that opens a prompt for a typed remote port.
const TYPED_PORT: &str = "@port";

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(id: &str, alias: &str, name: &str) -> PeerInfo {
        PeerInfo {
            id: id.into(),
            short: id[..8].into(),
            alias: Some(alias.into()),
            name: Some(name.into()),
        }
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(code, false);
    }

    #[test]
    fn stop_asks_for_peer_then_server_and_escape_steps_back() {
        let mut app = App::new();
        app.on_event(Event::Peers {
            peers: vec![
                peer("aaaaaaaa11", "peer1", "serverPrincipal"),
                peer("bbbbbbbb22", "peer2", "backup"),
            ],
        });

        press(&mut app, KeyCode::Enter); // Blocks -> Inside
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Enter); // open /stop
        assert!(matches!(app.screen, Screen::Flow { cmd: 5, .. }));

        press(&mut app, KeyCode::Char('j')); // peer2
        press(&mut app, KeyCode::Enter);
        match &app.screen {
            Screen::Flow { values, .. } => assert_eq!(values, &vec!["bbbbbbbb22".to_string()]),
            _ => panic!("expected server step"),
        }

        let list = app
            .outbox
            .iter()
            .find(|r| r["action"] == "SERVER_LIST")
            .expect("server list requested")
            .clone();
        assert_eq!(list["peer"], "bbbbbbbb22");
        let id = list["id"].as_str().unwrap().to_string();
        app.on_event(Event::Response {
            id,
            ok: true,
            message: "ok".into(),
            stdout: String::new(),
            stderr: String::new(),
            servers: Some(vec!["server1".into()]),
        });
        assert_eq!(app.rows(Pane::Commands)[0].value, "server1");

        press(&mut app, KeyCode::Esc); // drop peer2, back to the peer list
        assert!(matches!(&app.screen, Screen::Flow { values, .. } if values.is_empty()));
        press(&mut app, KeyCode::Esc); // leave /stop
        assert!(matches!(app.screen, Screen::Commands));
        press(&mut app, KeyCode::Esc); // leave command block
        assert_eq!(app.level, Level::Blocks);
    }

    #[test]
    fn stop_sends_action_with_chosen_peer_and_server() {
        let mut app = App::new();
        app.on_event(Event::Peers {
            peers: vec![peer("aaaaaaaa11", "peer1", "serverPrincipal")],
        });
        press(&mut app, KeyCode::Enter);
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter); // peer1
        app.servers.insert("aaaaaaaa11".into(), vec!["server1".into()]);
        press(&mut app, KeyCode::Enter); // server1

        let request = app.outbox.last().expect("request queued").clone();
        assert_eq!(request["action"], "SERVER_STOP");
        assert_eq!(request["peer"], "aaaaaaaa11");
        assert_eq!(request["serverId"], "server1");
        assert!(matches!(app.screen, Screen::Result { pending: Some(_), .. }));
    }

    #[test]
    fn user_name_is_edited_from_the_user_block() {
        let mut app = App::new();
        app.room.name = "serverLocal".into();
        press(&mut app, KeyCode::Char('l')); // Commands -> Server
        press(&mut app, KeyCode::Char('j')); // Server -> User
        assert_eq!(app.focus, Pane::User);
        press(&mut app, KeyCode::Enter); // Inside User
        press(&mut app, KeyCode::Enter); // edit name
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Enter);

        let request = app.outbox.last().expect("rename queued").clone();
        assert_eq!(request["cmd"], "rename");
        assert_eq!(request["name"], "serverLoca2");
    }

    #[test]
    fn tunnel_accepts_a_typed_remote_port_without_a_server() {
        let mut app = App::new();
        app.on_event(Event::Peers {
            peers: vec![peer("aaaaaaaa11", "peer1", "serverPrincipal")],
        });
        press(&mut app, KeyCode::Enter);
        for _ in 0..11 {
            press(&mut app, KeyCode::Char('j')); // /tunnel
        }
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter); // peer1
        press(&mut app, KeyCode::Enter); // "escribir puerto remoto"
        for c in "3000".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter); // confirm the remote port
        press(&mut app, KeyCode::Enter); // open "puerto local" (prefilled 25565)
        press(&mut app, KeyCode::Enter); // confirm it

        // Opening the port step also queued a SERVER_LIST, so look for the tunnel.
        let request = app
            .outbox
            .iter()
            .find(|r| r["cmd"] == "tunnel")
            .expect("tunnel queued")
            .clone();
        assert_eq!(request["cmd"], "tunnel");
        assert_eq!(request["peer"], "aaaaaaaa11");
        assert_eq!(request["targetPort"], 3000);
        assert_eq!(request["port"], 25565);
        assert!(request.get("serverId").is_none());
    }

    #[test]
    fn strip_ansi_removes_colour_codes() {
        assert_eq!(strip_ansi("\x1b[0;32mActivo\x1b[0m"), "Activo");
    }
}
