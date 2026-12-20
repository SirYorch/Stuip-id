use ratatui::{
    DefaultTerminal, Frame
};
use ratatui::widgets::{
    Block
};
use ratatui::style::Stylize;
use crossterm::event::KeyCode;


fn main() -> color_eyre::Result<()>  {
    color_eyre::install()?;
    ratatui::run(app)?;
    Ok(())
}

fn app(terminal: &mut DefaultTerminal) -> std::io::Result<()> {
    loop {
        terminal.draw(render)?;
        if let Some(key) = crossterm::event::read()?.as_key_press_event(){
            match key.code{
                KeyCode::Char('q')=>{
                    println!("q");
                    break Ok(());
                },
                KeyCode::Char('a') =>{
                    println!("a");
                },
                _ => println!("{}",key.code)
                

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

frame.render_widget(outer_block, outer_area);
frame.render_widget(inner_block, inner_area);
frame.render_widget(inner_block2, inner_area);

}
