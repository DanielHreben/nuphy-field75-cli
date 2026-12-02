//! Per-key colours (command 0x0B), as built by Field Console's FUN_0049e870.
//!
//! The keyboard takes a table of `[R, G, B]` per LED index. A key's LED index is
//! found from its keymap slot: the 0x1B table holds one LED index per slot
//! (FUN_004925a0), 0xFF meaning "no LED". There is no command to read the colours
//! back, so the CLI keeps the colours it last wrote per slot.

use std::collections::BTreeMap;

pub type Rgb = [u8; 3];

/// Colours by keymap slot index.
pub type SlotColours = BTreeMap<usize, Rgb>;

/// Build the 0x0B payload (`len` bytes) from per-slot colours and the 0x1B LED table.
/// Slots with no colour stay black; slots whose LED index is 0xFF or out of range are skipped.
pub fn build_table(colours: &SlotColours, led_of_slot: &[u8], len: usize) -> Vec<u8> {
    let mut t = vec![0u8; len];
    for (&slot, rgb) in colours {
        let Some(&led) = led_of_slot.get(slot) else {
            continue;
        };
        let i = led as usize * 3;
        if led != 0xFF && i + 3 <= len {
            t[i..i + 3].copy_from_slice(rgb);
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_colours_by_led_index() {
        let leds = [2u8, 0xFF, 0, 1];
        let mut c = SlotColours::new();
        c.insert(0, [1, 2, 3]); // slot 0 -> LED 2
        c.insert(1, [9, 9, 9]); // no LED
        c.insert(2, [4, 5, 6]); // slot 2 -> LED 0
        c.insert(9, [7, 7, 7]); // beyond the table
        let t = build_table(&c, &leds, 12);
        assert_eq!(t, vec![4, 5, 6, 0, 0, 0, 1, 2, 3, 0, 0, 0]);
    }
}
