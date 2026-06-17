use std::io;

use crossterm::{
    event::{
        self,
        Event::{self},
        KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
    },
    terminal,
};

pub mod keymap;
pub mod midi;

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

fn main() -> io::Result<()> {
    // Open the MIDI connection before touching the terminal, so a missing IAC
    // port fails cleanly without leaving us stuck in raw mode.
    let mut out = midi::MidiOut::open_iac()?;

    terminal::enable_raw_mode()?;
    loop {
        let code = read_char();
        match code {
            Ok(c) => {
                if let Some(note) = keymap::key_to_note(c) {
                    // Don't `?` here: that would propagate past the
                    // disable_raw_mode() below and leave the terminal broken.
                    if let Err(e) = out.play(note) {
                        println!("midi send error: {e}\r");
                    }
                }
            }
            Err(_) => {
                println!("interrupted\r");
                break;
            }
        }
    }
    terminal::disable_raw_mode()
}
