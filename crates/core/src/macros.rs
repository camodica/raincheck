//! Macros and the VIA protocol-11 macro buffer codec.
//! Workstream A owns this file.
//!
//! Format (review finding 10): macros are NUL-separated. Inside a macro,
//! `0x01` starts an action: `0x01 0x01 kc` tap, `0x01 0x02 kc` down,
//! `0x01 0x03 kc` up (kc is ONE basic keycode byte), `0x01 0x04 <ascii
//! digits> '|'` delay in ms. Any other byte is printable ASCII text.
//!
//! The firmware finds macro N by counting NUL bytes from the start of the
//! buffer, so no byte inside a macro may be 0x00: keycode bytes must be
//! non-zero, and text is printable ASCII (0x20..=0x7E).
//!
//! The write flow sets the last buffer byte to 0xFF while writing and to
//! 0x00 afterwards (review finding 10), so the encoded macros may use at
//! most `CAPACITY` = 511 bytes and the last byte is always 0x00.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Bytes the macros themselves may use (the last byte is the write guard).
pub const CAPACITY: usize = crate::MACRO_BYTES - 1;

const PREFIX: u8 = 0x01;
const TAP: u8 = 0x01;
const DOWN: u8 = 0x02;
const UP: u8 = 0x03;
const DELAY: u8 = 0x04;
const DELAY_END: u8 = b'|';

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroStep {
    /// Press and release a basic key (HID usage 0x04..=0xFF).
    Tap(u8),
    Down(u8),
    Up(u8),
    /// Printable ASCII only.
    Text(String),
    Delay(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macro {
    /// App-side name; the board does not store names.
    pub name: String,
    pub steps: Vec<MacroStep>,
}

impl Macro {
    pub fn is_empty(&self) -> bool {
        self.steps
            .iter()
            .all(|s| matches!(s, MacroStep::Text(t) if t.is_empty()))
    }
}

#[derive(Debug, Error, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub enum MacroError {
    #[error("macros need {needed} bytes but the keyboard only has {available}")]
    TooLarge { needed: usize, available: usize },
    #[error("macro text must be plain printable ASCII")]
    NonAscii,
    #[error("too many macros: {0}, the keyboard has 16 slots")]
    TooMany(usize),
    #[error("the macro buffer could not be read: {0}")]
    Malformed(String),
    #[error("a macro step uses an empty key")]
    EmptyKey,
}

fn is_text_byte(b: u8) -> bool {
    (0x20..=0x7E).contains(&b)
}

/// Bytes for one macro, without its NUL terminator.
fn encode_one(m: &Macro, out: &mut Vec<u8>) -> Result<(), MacroError> {
    for step in &m.steps {
        match step {
            MacroStep::Tap(k) | MacroStep::Down(k) | MacroStep::Up(k) => {
                if *k == 0 {
                    return Err(MacroError::EmptyKey);
                }
                let op = match step {
                    MacroStep::Tap(_) => TAP,
                    MacroStep::Down(_) => DOWN,
                    _ => UP,
                };
                out.extend_from_slice(&[PREFIX, op, *k]);
            }
            MacroStep::Text(t) => {
                if !t.bytes().all(is_text_byte) {
                    return Err(MacroError::NonAscii);
                }
                out.extend_from_slice(t.as_bytes());
            }
            MacroStep::Delay(ms) => {
                out.extend_from_slice(&[PREFIX, DELAY]);
                out.extend_from_slice(ms.to_string().as_bytes());
                out.push(DELAY_END);
            }
        }
    }
    Ok(())
}

/// Encode up to 16 macros into exactly `MACRO_BYTES` bytes, zero-padded.
/// Missing slots are empty. The last byte is always 0x00.
pub fn encode(macros: &[Macro]) -> Result<Vec<u8>, MacroError> {
    if macros.len() > crate::MACRO_COUNT {
        return Err(MacroError::TooMany(macros.len()));
    }
    let mut out = Vec::with_capacity(crate::MACRO_BYTES);
    for m in macros {
        encode_one(m, &mut out)?;
        out.push(0);
    }
    // Trailing NULs of trailing empty macros come free from the padding.
    while out.last() == Some(&0) {
        out.pop();
    }
    let needed = if out.is_empty() { 0 } else { out.len() + 1 };
    if needed > CAPACITY {
        return Err(MacroError::TooLarge {
            needed,
            available: CAPACITY,
        });
    }
    out.resize(crate::MACRO_BYTES, 0);
    Ok(out)
}

/// Decode the macro buffer into 16 macros (names left empty). Adjacent
/// text runs come back as one `Text` step.
pub fn decode(buf: &[u8]) -> Result<Vec<Macro>, MacroError> {
    let bad = |at: usize, what: &str| MacroError::Malformed(format!("{what} at byte {at}"));
    let mut macros = Vec::with_capacity(crate::MACRO_COUNT);
    let mut steps: Vec<MacroStep> = Vec::new();
    let mut text = String::new();
    let mut i = 0;

    fn flush(text: &mut String, steps: &mut Vec<MacroStep>) {
        if !text.is_empty() {
            steps.push(MacroStep::Text(std::mem::take(text)));
        }
    }

    while macros.len() < crate::MACRO_COUNT && i < buf.len() {
        let b = buf[i];
        match b {
            0x00 => {
                flush(&mut text, &mut steps);
                macros.push(Macro {
                    name: String::new(),
                    steps: std::mem::take(&mut steps),
                });
                i += 1;
            }
            PREFIX => {
                flush(&mut text, &mut steps);
                let op = *buf.get(i + 1).ok_or_else(|| bad(i, "truncated action"))?;
                match op {
                    TAP | DOWN | UP => {
                        let k = *buf
                            .get(i + 2)
                            .ok_or_else(|| bad(i, "truncated key action"))?;
                        if k == 0 {
                            return Err(bad(i + 2, "empty key"));
                        }
                        steps.push(match op {
                            TAP => MacroStep::Tap(k),
                            DOWN => MacroStep::Down(k),
                            _ => MacroStep::Up(k),
                        });
                        i += 3;
                    }
                    DELAY => {
                        let start = i + 2;
                        let end = buf[start.min(buf.len())..]
                            .iter()
                            .position(|b| *b == DELAY_END)
                            .map(|p| start + p)
                            .ok_or_else(|| bad(i, "unterminated delay"))?;
                        let digits = &buf[start..end];
                        if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
                            return Err(bad(start, "bad delay"));
                        }
                        let ms: u32 = std::str::from_utf8(digits)
                            .ok()
                            .and_then(|s| s.parse().ok())
                            .ok_or_else(|| bad(start, "delay too long"))?;
                        steps.push(MacroStep::Delay(ms));
                        i = end + 1;
                    }
                    other => return Err(bad(i + 1, &format!("unknown action 0x{other:02X}"))),
                }
            }
            b if is_text_byte(b) => {
                text.push(b as char);
                i += 1;
            }
            b => return Err(bad(i, &format!("unexpected byte 0x{b:02X}"))),
        }
    }
    // A buffer that ends mid-macro (only possible if it is shorter than
    // the board's) keeps what was read.
    flush(&mut text, &mut steps);
    if !steps.is_empty() {
        macros.push(Macro {
            name: String::new(),
            steps,
        });
    }
    macros.resize(crate::MACRO_COUNT, Macro::default());
    Ok(macros)
}

/// Bytes the given macros take once encoded, including the NUL that ends
/// the last non-empty macro (for the memory meter; compare with
/// `CAPACITY`). Never fails: text that isn't ASCII counts its UTF-8 bytes,
/// and macros past the 16th count too.
pub fn encoded_len(macros: &[Macro]) -> usize {
    let mut total = 0;
    let mut last_end = 0;
    for m in macros {
        for step in &m.steps {
            total += match step {
                MacroStep::Tap(_) | MacroStep::Down(_) | MacroStep::Up(_) => 3,
                MacroStep::Text(t) => t.len(),
                MacroStep::Delay(ms) => 3 + ms.to_string().len(),
            };
        }
        total += 1;
        if !m.is_empty() {
            last_end = total;
        }
    }
    last_end
}

#[cfg(test)]
mod tests {
    use super::*;
    use MacroStep::*;

    fn m(steps: Vec<MacroStep>) -> Macro {
        Macro {
            name: String::new(),
            steps,
        }
    }

    fn sample() -> Vec<Macro> {
        let mut v = vec![
            // Ctrl+Shift+Esc (Task Manager)
            m(vec![Down(0xE0), Down(0xE1), Tap(0x29), Up(0xE1), Up(0xE0)]),
            m(vec![Text("hello, world!".into()), Tap(0x28)]),
            Macro::default(),
            m(vec![Delay(250), Text("a|b".into()), Delay(0)]),
        ];
        v.resize(crate::MACRO_COUNT, Macro::default());
        v
    }

    #[test]
    fn empty_is_all_zero() {
        let b = encode(&[]).unwrap();
        assert_eq!(b, vec![0; crate::MACRO_BYTES]);
        assert_eq!(decode(&b).unwrap(), vec![Macro::default(); 16]);
        assert_eq!(encoded_len(&[]), 0);
    }

    #[test]
    fn exact_bytes() {
        let b = encode(&[m(vec![Tap(0x04)]), m(vec![Text("Hi".into()), Delay(50)])]).unwrap();
        assert_eq!(b.len(), 512);
        assert_eq!(
            &b[..14],
            &[1, 1, 4, 0, b'H', b'i', 1, 4, b'5', b'0', b'|', 0, 0, 0]
        );
        assert!(b[11..].iter().all(|x| *x == 0));
    }

    #[test]
    fn round_trip() {
        let macros = sample();
        let b = encode(&macros).unwrap();
        assert_eq!(b.len(), crate::MACRO_BYTES);
        assert_eq!(decode(&b).unwrap(), macros);
        assert_eq!(*b.last().unwrap(), 0);
    }

    #[test]
    fn adjacent_text_merges() {
        let b = encode(&[m(vec![Text("ab".into()), Text("cd".into())])]).unwrap();
        assert_eq!(decode(&b).unwrap()[0], m(vec![Text("abcd".into())]));
    }

    #[test]
    fn encoded_len_matches_encode() {
        let macros = sample();
        let b = encode(&macros).unwrap();
        let used = b.iter().rposition(|x| *x != 0).unwrap() + 2;
        assert_eq!(encoded_len(&macros), used);
        // Empty slots in the middle still cost one byte each.
        let two = [m(vec![Tap(4)]), Macro::default(), m(vec![Tap(5)])];
        assert_eq!(encoded_len(&two), 4 + 1 + 4);
    }

    #[test]
    fn too_large() {
        let big = m(vec![Text("x".repeat(CAPACITY))]);
        assert_eq!(
            encode(&[big]),
            Err(MacroError::TooLarge {
                needed: CAPACITY + 1,
                available: CAPACITY
            })
        );
        let fits = m(vec![Text("x".repeat(CAPACITY - 1))]);
        let b = encode(std::slice::from_ref(&fits)).unwrap();
        assert_eq!(b[CAPACITY], 0);
        assert_eq!(decode(&b).unwrap()[0], fits);
        assert_eq!(encoded_len(&[fits]), CAPACITY);
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(
            encode(&[m(vec![Text("héllo".into())])]),
            Err(MacroError::NonAscii)
        );
        assert_eq!(
            encode(&[m(vec![Text("tab\there".into())])]),
            Err(MacroError::NonAscii)
        );
        assert_eq!(encode(&[m(vec![Tap(0)])]), Err(MacroError::EmptyKey));
        assert_eq!(
            encode(&vec![Macro::default(); 17]),
            Err(MacroError::TooMany(17))
        );
    }

    #[test]
    fn decode_rejects_garbage() {
        let mut b = vec![0u8; 512];
        b[0] = 0x80;
        assert!(matches!(decode(&b), Err(MacroError::Malformed(_))));
        b[0] = 1;
        b[1] = 9;
        assert!(matches!(decode(&b), Err(MacroError::Malformed(_))));
        let mut b = vec![0u8; 512];
        b[..4].copy_from_slice(&[1, 4, b'1', b'2']); // no '|'
        assert!(matches!(decode(&b), Err(MacroError::Malformed(_))));
        let b = vec![0xFFu8; 512];
        assert!(matches!(decode(&b), Err(MacroError::Malformed(_))));
    }

    #[test]
    fn decode_ignores_bytes_after_16th_macro() {
        let mut b = encode(&sample()).unwrap();
        b[511] = 0xFF; // write guard left set
        assert_eq!(decode(&b).unwrap(), sample());
    }
}
