use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Paragraph, RatatuiLogo};
use ratatui::Frame;

use crate::app::{App, Level, Pane, Prompt, Screen, COMMANDS};

pub fn render(frame: &mut Frame, app: &App) {
    let [title_area, main_area, status_area] = Layout::vertical([
        Constraint::Length(5),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    let [commands_area, right_area] =
        Layout::horizontal([Constraint::Percentage(70), Constraint::Percentage(30)]).areas(main_area);
    let [server_area, user_area] =
        Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(right_area);

    render_title(frame, title_area, app);
    render_block(frame, commands_area, Pane::Commands, app, &commands_title(app));
    render_block(frame, server_area, Pane::Server, app, " Servidor ");
    render_block(frame, user_area, Pane::User, app, " Usuario ");
    render_status(frame, status_area, app);
}

fn render_title(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Line::from(format!(" STUIP-ID · sala {} ", app.room.room)).centered());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    frame.render_widget(RatatuiLogo::small(), inner);
}

fn commands_title(app: &App) -> String {
    match &app.screen {
        Screen::Commands => " Comandos ".into(),
        Screen::Flow { cmd, values } => {
            let path: String = values.iter().map(|v| format!(" › {v}")).collect();
            format!(" {}{} ", COMMANDS[*cmd].name, path)
        }
        Screen::Result { title, .. } => format!(" {title} "),
    }
}

fn hint(app: &App) -> &'static str {
    match app.level {
        Level::Blocks => "hjkl mover · Enter entrar · q salir",
        Level::Inside => "jk mover · Enter abrir · Esc atrás · / buscar",
    }
}

fn render_block(frame: &mut Frame, area: Rect, pane: Pane, app: &App, title: &str) {
    let focused = app.focus == pane;
    let inside = focused && app.level == Level::Inside;
    let border = if focused { Color::Cyan } else { Color::DarkGray };

    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title(Line::from(title.to_string()).centered());
    if focused {
        block = block.title_bottom(Line::from(format!(" {} ", hint(app))).right_aligned());
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = app.rows(pane);
    let query = app.queries[pane as usize].as_deref().map(str::to_lowercase);
    let items: Vec<ListItem> = rows
        .iter()
        .map(|row| {
            let matches = query
                .as_deref()
                .is_some_and(|q| !q.is_empty() && row.label.to_lowercase().contains(q));
            let style = if matches {
                Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            ListItem::new(row.label.clone()).style(style)
        })
        .collect();

    let highlight = if inside {
        Style::new().reversed()
    } else {
        Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    };
    let symbol = if inside { "> " } else { "» " };
    let list = List::new(items).highlight_style(highlight).highlight_symbol(symbol);

    let mut state = ListState::default();
    if focused && !rows.is_empty() {
        state.select(Some(app.sel[pane as usize].min(rows.len() - 1)));
    }
    frame.render_stateful_widget(list, inner, &mut state);
}

fn render_status(frame: &mut Frame, area: Rect, app: &App) {
    let Some(prompt) = &app.prompt else {
        let (label, color) = match app.level {
            Level::Blocks => (" BLOCKS ", Color::Blue),
            Level::Inside => (" INSIDE ", Color::Green),
        };
        let spans = vec![
            Span::styled(label, Style::new().fg(Color::Black).bg(color)),
            Span::from(format!(" {}", app.status)).dark_gray(),
        ];
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
        return;
    };

    let (label, color, prefix, input) = match prompt {
        Prompt::Search { input, .. } => (" SEARCH ", Color::Yellow, "/".to_string(), input),
        Prompt::Name(input) => (" EDIT ", Color::Magenta, "nombre: ".to_string(), input),
        Prompt::Room(input) => (" EDIT ", Color::Magenta, "sala: ".to_string(), input),
        Prompt::FlowText { label, input } => (" EDIT ", Color::Magenta, format!("{label}: "), input),
    };

    let spans = vec![
        Span::styled(label, Style::new().fg(Color::Black).bg(color)),
        Span::from(format!(" {prefix}")),
        Span::from(input.buffer.clone()),
        Span::from("   Enter confirmar · Esc cancelar").dark_gray(),
    ];
    frame.render_widget(Paragraph::new(Line::from(spans)), area);

    let column = label.chars().count() + 1 + prefix.chars().count();
    let x = area.x + column as u16 + input.column();
    frame.set_cursor_position((x, area.y));
}
