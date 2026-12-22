use crossterm::event::KeyCode;
use ratatui::style::Stylize;
use ratatui::widgets::{
    Block,
    Paragraph,
};
use ratatui_core::layout::Rect;
use ratatui::{DefaultTerminal, Frame};
use ratatui::layout::{
    Constraint, Direction, Layout
};

fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;
    ratatui::run(app)?;
    Ok(())
}

fn app(terminal: &mut DefaultTerminal) -> std::io::Result<()> {
    loop {
        terminal.draw(render)?;
        if let Some(key) = crossterm::event::read()?.as_key_press_event() {
            // Key commands

            match key.code {
                KeyCode::Char('q') => {
                    println!("q");
                    break Ok(());
                }
                KeyCode::Char('a') => {
                    println!("a");
                }
                _ => println!("{}", key.code),
            }
        }
    }
}

fn render(frame: &mut Frame) {
    let outer_block = Block::bordered().title("Outer");
    let inner_block = Block::bordered().title("Inner").green().bold();
    let inner_block2 = Block::bordered().title("Inner2").blue().bold();

    let outer_area = frame.area();
    let inner_area = outer_block.inner(outer_area);

    let layout= Layout::default().direction(Direction::Vertical).constraints(vec![
        Constraint::Percentage(20),
        Constraint::Percentage(60),
    ]).split(frame.area());

    frame.render_widget(outer_block,layout[0]);
    frame.render_widget(inner_block, layout[1]);
}
