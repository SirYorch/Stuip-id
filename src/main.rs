use crossterm::event::KeyCode;
use ratatui::style::Stylize;
use ratatui::widgets::{
    Block,
    Paragraph,
    BorderType,
    RatatuiLogo,
};
use ratatui::text::Line;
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
                _ => {},
            }
        }
    }
}

fn render(frame: &mut Frame) {

    let mainLayout= Layout::default().direction(Direction::Vertical).constraints(vec![
        Constraint::Percentage(20),
        Constraint::Percentage(80),
    ]).split(frame.area());

    let title = Block::new().title(Line::from("Title").centered());
    let main = Block::new();
    let workspace = Block::bordered().title("Commands").border_type(BorderType::Rounded);
;
    let info = Block::bordered().title(Line::from("Information").centered()).blue().border_type(BorderType::Rounded);
;//.bold();
    //let main_area = main.inner(main);
    let server = Block::bordered().title(Line::from("Server").centered()).blue().border_type(BorderType::Rounded);
;

    let secondaryLayout = Layout::default().direction(Direction::Horizontal).constraints(vec![
        Constraint::Percentage(75),
        Constraint::Percentage(25),
    ]).split(mainLayout[1]);
    let thirdLayout = Layout::default().direction(Direction::Vertical).constraints(vec![
        Constraint::Percentage(100),
        Constraint::Percentage(30),
    ]).split(secondaryLayout[1]);

    //let inner_area = outer_block.inner(outer_area);

    frame.render_widget(RatatuiLogo::small(), mainLayout[0]);
    frame.render_widget(main, mainLayout[1]);
    frame.render_widget(workspace, secondaryLayout[0]);
    frame.render_widget(info, thirdLayout[0]);
    frame.render_widget(server, thirdLayout[1])
}
