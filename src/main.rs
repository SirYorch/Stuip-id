mod app;
mod peer;
mod ui;

use std::io;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use color_eyre::eyre::eyre;
use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::DefaultTerminal;
use serde_json::json;

use app::App;
use peer::{Event, PeerProcess};

fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;

    let mut args = std::env::args().skip(1);
    let room = args
        .next()
        .ok_or_else(|| eyre!("Usage: cli <room-name> [peer-name]"))?;
    let name = args.next();

    let (events_tx, events_rx) = mpsc::channel();
    let mut peer = PeerProcess::spawn(&room, name.as_deref(), events_tx)?;

    let result = ratatui::run(|terminal| run(terminal, &mut peer, &events_rx));
    peer.shutdown();
    result?;
    Ok(())
}

fn run(
    terminal: &mut DefaultTerminal,
    peer: &mut PeerProcess,
    events: &Receiver<Event>,
) -> io::Result<()> {
    let mut app = App::new();
    peer.request(&json!({ "cmd": "hello" }))?;

    loop {
        while let Ok(event) = events.try_recv() {
            app.on_event(event);
        }
        flush(&mut app, peer)?;
        if app.quit {
            break;
        }

        terminal.draw(|frame| ui::render(frame, &app))?;

        if event::poll(Duration::from_millis(100))? {
            if let TermEvent::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL)
                        && key.code == KeyCode::Char('c');
                    app.on_key(key.code, ctrl_c);
                }
            }
        }
        flush(&mut app, peer)?;
    }
    Ok(())
}

fn flush(app: &mut App, peer: &mut PeerProcess) -> io::Result<()> {
    for request in app.outbox.drain(..) {
        peer.request(&request)?;
    }
    Ok(())
}
