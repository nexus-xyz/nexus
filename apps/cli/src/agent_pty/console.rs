//! The person's keys on a Windows console. With virtual terminal input on, the console gives each key as the
//! characters a terminal sends for it, one key event each, in UTF-16: Enter is `\r`, an arrow is `ESC [ A`, and a
//! letter outside the Basic Multilingual Plane is two events, its two surrogates.

/// The bytes the terminal gets for key events, each `(character, repeat count)`: UTF-8, with each character repeated
/// as often as the console counted the key. `high` keeps a high surrogate whose low half has not come yet.
pub fn utf8(keys: &[(u16, u16)], high: &mut Option<u16>) -> Vec<u8> {
    let mut units: Vec<u16> = high.take().into_iter().collect();
    for &(unit, repeat) in keys {
        units.extend(std::iter::repeat_n(unit, usize::from(repeat.max(1))));
    }
    if units.last().is_some_and(|unit| (0xD800..0xDC00).contains(unit)) {
        *high = units.pop();
    }
    String::from_utf16_lossy(&units).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_utf8_with_their_repeats_and_a_split_surrogate_waits_for_its_half() {
        let mut high = None;
        let arrow_up = [(0x1b, 1), (u16::from(b'['), 1), (u16::from(b'A'), 1)];
        assert_eq!(utf8(&arrow_up, &mut high), b"\x1b[A");
        assert_eq!(utf8(&[(u16::from(b'x'), 3), (0x00e9, 1)], &mut high), "xxxé".as_bytes());
        // U+1F600 is D83D DE00: its halves may come in two reads.
        assert_eq!(utf8(&[(u16::from(b'a'), 1), (0xD83D, 1)], &mut high), b"a");
        assert_eq!(high, Some(0xD83D));
        assert_eq!(utf8(&[(0xDE00, 1)], &mut high), "😀".as_bytes());
        assert_eq!(high, None);
    }
}
