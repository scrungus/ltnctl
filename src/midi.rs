use std::io;
use std::thread;
use std::time::Duration;

use midir::{MidiOutput, MidiOutputConnection};

const NOTE_ON: u8 = 0x90; // status: note-on, channel 0
const NOTE_OFF: u8 = 0x80; // status: note-off, channel 0
const VELOCITY: u8 = 100;
const NOTE_DURATION: Duration = Duration::from_millis(120);

/// A live MIDI output connection to the IAC bus.
pub struct MidiOut {
    conn: MidiOutputConnection,
}

impl MidiOut {
    /// Open the first available IAC output port.
    pub fn open_iac() -> io::Result<MidiOut> {
        let midi_out = MidiOutput::new("lumactl").map_err(to_io)?;

        let ports = midi_out.ports();
        let port = ports
            .iter()
            .find(|p| {
                midi_out
                    .port_name(p)
                    .map(|name| name.contains("IAC"))
                    .unwrap_or(false)
            })
            .ok_or_else(|| {
                let available: Vec<String> =
                    ports.iter().filter_map(|p| midi_out.port_name(p).ok()).collect();
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("no IAC output port found; available ports: {available:?}"),
                )
            })?;

        // connect() consumes midi_out and hands back the live connection.
        let conn = midi_out.connect(port, "lumactl-out").map_err(to_io)?;
        Ok(MidiOut { conn })
    }

    /// Fire-and-forget: emit a self-contained note-on/note-off pair.
    ///
    /// Terminal key events give us presses, not releases, so we synthesize the
    /// release ourselves after a fixed hold. This blocks the caller for
    /// `NOTE_DURATION` — fine for a test rig, not for the real spine.
    pub fn play(&mut self, note: u8) -> io::Result<()> {
        self.conn.send(&[NOTE_ON, note, VELOCITY]).map_err(to_io)?;
        thread::sleep(NOTE_DURATION);
        self.conn.send(&[NOTE_OFF, note, 0]).map_err(to_io)?;
        Ok(())
    }
}

/// midir's error types don't convert to `io::Error` on their own; funnel them
/// through their `Display` text so the whole program can speak `io::Result`.
fn to_io<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::other(e.to_string())
}
