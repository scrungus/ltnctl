use std::io;

use crossterm::{
    event::{
        self,
        Event::{self},
        KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
    },
    terminal,
};

pub fn read_char() -> io::Result<char> {
    loop {
        if let Event::Key(KeyEvent {
            code: KeyCode::Char(c),
            kind: KeyEventKind::Press,
            modifiers,
            ..
        }) = event::read()?
        {
            if c == 'c' && modifiers.contains(KeyModifiers::CONTROL) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "interrupted by user",
                ));
            }
            return Ok(c);
        }
    }
}

// pub fn read_line() -> io::Result<String> {
//     let mut line = String::new();
//     loop {
//         if let Event::Key(KeyEvent {
//             code,
//             kind: KeyEventKind::Press,
//             ..
//         }) = event::read()?
//         {
//             match code {
//                 KeyCode::Enter => {
//                     break;
//                 }
//                 KeyCode::Char(c) => {
//                     line.push(c);
//                 }
//                 _ => {}
//             }
//         }
//     }
//     Ok(line)
// }

fn main() -> io::Result<()> {
    terminal::enable_raw_mode()?;
    loop {
        let code = read_char();
        match code {
            Ok(_) => {
                println!("{:?}\r", code);
            }
            Err(_) => {
                println!("interrupted\r");
                break;
            }
        }
    }
    terminal::disable_raw_mode()
}
