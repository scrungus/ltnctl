/// Map a PC keyboard key to a MIDI note number (0–127), or `None` if unmapped.
///
/// Standard "musical typing" layout: the home row is the white keys and the
/// top row is the black keys, so the two rows together form a piano keyboard
/// starting at middle C (60). `r` and `i` are intentionally unmapped — there
/// is no black key between E/F or B/C.
pub fn key_to_note(c: char) -> Option<u8> {
    match c {
        // white keys (home row): C D E F G A B C D E
        'a' => Some(60), // C  (middle C)
        's' => Some(62), // D
        'd' => Some(64), // E
        'f' => Some(65), // F
        'g' => Some(67), // G
        'h' => Some(69), // A
        'j' => Some(71), // B
        'k' => Some(72), // C
        'l' => Some(74), // D
        ';' => Some(76), // E

        // black keys (top row): C# D#   F# G# A#   C# D#
        'w' => Some(61), // C#
        'e' => Some(63), // D#
        't' => Some(66), // F#
        'y' => Some(68), // G#
        'u' => Some(70), // A#
        'o' => Some(73), // C#
        'p' => Some(75), // D#

        _ => None,
    }
}