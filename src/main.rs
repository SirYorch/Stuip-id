use color_eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Paragraph, RatatuiLogo};
use ratatui::{DefaultTerminal, Frame};

/// Peer commands offered in the command list: (command, arguments).
const COMMANDS: &[(&str, &str)] = &[
    ("/peers", ""),
    ("/create", "<peer> <server> <plantilla>"),
    ("/list", "<peer>"),
    ("/status", "<peer> <server>"),
    ("/start", "<peer> <server>"),
    ("/stop", "<peer> <server>"),
    ("/restart", "<peer> <server>"),
    ("/delete", "<peer> <server>"),
    ("/config", "<peer> <server> <clave> <valor>"),
    ("/command", "<peer> <server> <comando>"),
    ("/tunnel", "<peer> <server> [puerto]"),
    ("/tunnels", ""),
    ("/untunnel", "<puerto>"),
    ("/quit", ""),
];

fn main() -> Result<()> {
    color_eyre::install()?;
    ratatui::run(|terminal| App::new().run(terminal))?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Commands,
    Server,
    User,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Normal,
    Insert,
    Search,
}

/// A selectable list inside one bordered block, with an optional search query.
struct Panel {
    title: &'static str,
    items: Vec<String>,
    selected: usize,
    query: Option<String>,
}

impl Panel {
    fn new(title: &'static str, items: Vec<String>) -> Self {
        Self { title, items, selected: 0, query: None }
    }

    fn select_next(&mut self) {
        if self.selected + 1 < self.items.len() {
            self.selected += 1;
        }
    }

    fn select_prev(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    fn select_first(&mut self) {
        self.selected = 0;
    }

    fn select_last(&mut self) {
        self.selected = self.items.len().saturating_sub(1);
    }

    fn is_match(&self, item: &str) -> bool {
        self.query
            .as_deref()
            .is_some_and(|q| !q.is_empty() && item.to_lowercase().contains(&q.to_lowercase()))
    }

    /// Moves to the next (or previous) item that matches the query, wrapping around.
    fn jump_to_match(&mut self, forward: bool, include_current: bool) {
        let n = self.items.len();
        if n == 0 || self.query.is_none() {
            return;
        }
        let offset = if include_current { 0 } else { 1 };
        for step in offset..offset + n {
            let idx = if forward {
                (self.selected + step) % n
            } else {
                (self.selected + n - step % n) % n
            };
            if self.is_match(&self.items[idx]) {
                self.selected = idx;
                return;
            }
        }
    }
}

struct App {
    focus: Pane,
    mode: Mode,
    /// Text being typed in insert mode (commands) or search mode (any pane).
    buffer: String,
    /// Byte index of the cursor inside `buffer`.
    cursor: usize,
    search_target: Pane,
    commands: Panel,
    server: Panel,
    user: Panel,
    status: String,
    quit: bool,
}

impl App {
    fn new() -> Self {
        // Placeholder data: the TUI is not yet connected to the peer process.
        let server = Panel::new(
            "Servidor",
            vec![
                "Sala: hackathon-room".into(),
                "ID de sala: 3f9a1c2b".into(),
                "Usuarios conectados: 2".into(),
                "  ID        Peer    Nombre".into(),
                "  a1b2c3d4  peer1   serverPrincipal".into(),
                "  e5f6a7b8  peer2   backupNode".into(),
            ],
        );
        let user = Panel::new(
            "Usuario",
            vec![
                "ID: 9f8e7d6c5b4a".into(),
                "Peer: peer0 (tú)".into(),
                "Nombre: serverLocal".into(),
            ],
        );
        let commands = Panel::new(
            "Comandos",
            COMMANDS
                .iter()
                .map(|(name, args)| format!("{name:<10} {args}").trim_end().to_string())
                .collect(),
        );

        Self {
            focus: Pane::Commands,
            mode: Mode::Normal,
            buffer: String::new(),
            cursor: 0,
            search_target: Pane::Commands,
            commands,
            server,
            user,
            status: "h/j/k/l mover · / buscar · i/a editar · q salir".into(),
            quit: false,
        }
    }

    fn run(mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        while !self.quit {
            terminal.draw(|frame| self.render(frame))?;
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    self.on_key(key);
                }
            }
        }
        Ok(())
    }

    fn panel_mut(&mut self, pane: Pane) -> &mut Panel {
        match pane {
            Pane::Commands => &mut self.commands,
            Pane::Server => &mut self.server,
            Pane::User => &mut self.user,
        }
    }

    fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match self.mode {
            Mode::Normal => self.on_normal(key.code),
            Mode::Insert => self.on_insert(key.code),
            Mode::Search => self.on_search(key.code),
        }
    }

    fn on_normal(&mut self, code: KeyCode) {
        match code {
            // Movement: h/l switch between the command list and the right column,
            // j/k move through the focused block, Tab switches server/user.
            KeyCode::Char('h') | KeyCode::Left => self.focus = Pane::Commands,
            KeyCode::Char('l') | KeyCode::Right => {
                if self.focus == Pane::Commands {
                    self.focus = Pane::Server;
                }
            }
            KeyCode::Tab => {
                self.focus = match self.focus {
                    Pane::Server => Pane::User,
                    Pane::User => Pane::Server,
                    Pane::Commands => Pane::Commands,
                };
            }
            KeyCode::Char('j') | KeyCode::Down => self.panel_mut(self.focus).select_next(),
            KeyCode::Char('k') | KeyCode::Up => self.panel_mut(self.focus).select_prev(),
            KeyCode::Char('g') => self.panel_mut(self.focus).select_first(),
            KeyCode::Char('G') => self.panel_mut(self.focus).select_last(),

            // Search inside the focused block.
            KeyCode::Char('/') => {
                self.mode = Mode::Search;
                self.search_target = self.focus;
                self.buffer.clear();
                self.cursor = 0;
            }
            KeyCode::Char('n') => self.panel_mut(self.focus).jump_to_match(true, false),
            KeyCode::Char('N') => self.panel_mut(self.focus).jump_to_match(false, false),

            // Modifications: i inserts before the cursor, a appends after it.
            KeyCode::Char('i') => self.enter_insert(false),
            KeyCode::Char('a') => self.enter_insert(true),

            KeyCode::Enter => {
                if self.focus == Pane::Commands {
                    let (name, args) = COMMANDS[self.commands.selected];
                    self.buffer = if args.is_empty() {
                        name.to_string()
                    } else {
                        format!("{name} ")
                    };
                    self.cursor = self.buffer.len();
                    self.mode = Mode::Insert;
                }
            }
            KeyCode::Esc => {
                self.commands.query = None;
                self.server.query = None;
                self.user.query = None;
                self.status.clear();
            }
            KeyCode::Char('q') => self.quit = true,
            _ => {}
        }
    }

    fn enter_insert(&mut self, after_cursor: bool) {
        if self.focus != Pane::Commands {
            self.status = "La edición solo está disponible en Comandos".into();
            return;
        }
        if after_cursor && self.cursor < self.buffer.len() {
            self.cursor = self.next_char_boundary();
        }
        self.mode = Mode::Insert;
    }

    fn on_insert(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                let text = self.buffer.trim().to_string();
                self.status = if text.is_empty() {
                    "Nada que enviar".into()
                } else {
                    format!("Comando listo: {text}")
                };
                self.buffer.clear();
                self.cursor = 0;
                self.mode = Mode::Normal;
            }
            other => {
                self.edit_buffer(other);
            }
        }
    }

    fn on_search(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                let query = self.buffer.trim().to_string();
                let target = self.search_target;
                let panel = self.panel_mut(target);
                panel.query = if query.is_empty() { None } else { Some(query) };
                panel.jump_to_match(true, true);
                self.focus = target;
                self.mode = Mode::Normal;
                self.buffer.clear();
                self.cursor = 0;
            }
            other => {
                self.edit_buffer(other);
            }
        }
    }

    /// Shared text editing for the insert and search prompts.
    fn edit_buffer(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(c) => {
                self.buffer.insert(self.cursor, c);
                self.cursor += c.len_utf8();
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    let prev = self.prev_char_boundary();
                    self.buffer.drain(prev..self.cursor);
                    self.cursor = prev;
                }
            }
            KeyCode::Left => self.cursor = self.prev_char_boundary(),
            KeyCode::Right => self.cursor = self.next_char_boundary(),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.buffer.len(),
            _ => {}
        }
    }

    fn prev_char_boundary(&self) -> usize {
        self.buffer[..self.cursor]
            .char_indices()
            .last()
            .map_or(0, |(idx, _)| idx)
    }

    fn next_char_boundary(&self) -> usize {
        self.buffer[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    fn render(&self, frame: &mut Frame) {
        let [title_area, main_area, status_area] = Layout::vertical([
            Constraint::Length(5),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(frame.area());

        let [commands_area, right_area] =
            Layout::horizontal([Constraint::Percentage(70), Constraint::Percentage(30)])
                .areas(main_area);
        let [server_area, user_area] =
            Layout::vertical([Constraint::Percentage(65), Constraint::Percentage(35)])
                .areas(right_area);

        self.render_title(frame, title_area);
        self.render_commands(frame, commands_area);
        self.render_panel(frame, server_area, &self.server, self.focus == Pane::Server);
        self.render_panel(frame, user_area, &self.user, self.focus == Pane::User);
        self.render_status(frame, status_area);
    }

    fn render_title(&self, frame: &mut Frame, area: Rect) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .title(Line::from(" STUIP-ID ").centered());
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(RatatuiLogo::small(), inner);
    }

    fn block(&self, title: &'static str, focused: bool) -> Block<'static> {
        let color = if focused { Color::Cyan } else { Color::DarkGray };
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(color))
            .title(Line::from(format!(" {title} ")).centered())
    }

    fn list_widget<'a>(&self, panel: &'a Panel) -> List<'a> {
        let items: Vec<ListItem> = panel
            .items
            .iter()
            .map(|item| {
                let style = if panel.is_match(item) {
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                } else {
                    Style::new()
                };
                ListItem::new(item.as_str()).style(style)
            })
            .collect();
        List::new(items)
            .highlight_style(Style::new().reversed())
            .highlight_symbol("> ")
    }

    fn render_list_state(&self, panel: &Panel) -> ListState {
        let selected = (!panel.items.is_empty()).then_some(panel.selected);
        ListState::default().with_selected(selected)
    }

    fn render_panel(&self, frame: &mut Frame, area: Rect, panel: &Panel, focused: bool) {
        let block = self.block(panel.title, focused);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_stateful_widget(
            self.list_widget(panel),
            inner,
            &mut self.render_list_state(panel),
        );
    }

    /// The command block keeps a one-line input at its bottom edge for i/a editing.
    fn render_commands(&self, frame: &mut Frame, area: Rect) {
        let focused = self.focus == Pane::Commands;
        let block = self.block(self.commands.title, focused);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let [list_area, input_area] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);

        frame.render_stateful_widget(
            self.list_widget(&self.commands),
            list_area,
            &mut self.render_list_state(&self.commands),
        );

        if self.mode == Mode::Insert {
            let line = Line::from(vec![Span::from("> ").cyan(), Span::from(self.buffer.as_str())]);
            frame.render_widget(Paragraph::new(line), input_area);
            let col = self.buffer[..self.cursor].chars().count() as u16 + 2;
            frame.set_cursor_position((input_area.x + col, input_area.y));
        } else {
            let hint = Line::from("i/a para editar · Enter carga el comando").dark_gray();
            frame.render_widget(Paragraph::new(hint), input_area);
        }
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let (label, color) = match self.mode {
            Mode::Normal => (" NORMAL ", Color::Blue),
            Mode::Insert => (" INSERT ", Color::Green),
            Mode::Search => (" SEARCH ", Color::Yellow),
        };
        let mut spans = vec![Span::from(label).fg(Color::Black).bg(color)];

        if self.mode == Mode::Search {
            spans.push(Span::from(format!(" /{}", self.buffer)));
            let col = self.buffer[..self.cursor].chars().count() as u16 + 2 + label.len() as u16;
            frame.set_cursor_position((area.x + col, area.y));
        } else {
            spans.push(Span::from(format!(" {}", self.status)).dark_gray());
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }
}
