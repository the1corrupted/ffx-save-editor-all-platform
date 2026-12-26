//! Tests of `ffx-core/src/schema.rs`.

use super::*;
use crate::changes;
use crate::tests::fixtures::{changed, later};

/// Two places that write the same bit would undo each other's work.
#[test]
fn no_bit_belongs_to_two_fields() {
    let mut owner = vec![[None; 8]; SAVE_LEN];
    let mut take = |offset: usize, bit: usize, who: String| {
        let place = &mut owner[offset][bit];
        assert!(place.is_none(), "{offset}.{bit} belongs to {who} and {}", place.as_ref().unwrap());
        *place = Some(Box::leak(who.into_boxed_str()) as &str);
    };
    for f in fields() {
        // Not the bits left over: number 87 of the abilities is only Yojimbo's, and `SPECIAL_ABILITIES` has it.
        let bits = f.bits();
        for (offset, bit) in f.offsets().flat_map(|at| (0..8 * f.size).map(move |bit| (at + bit / 8, bit))) {
            if bits[bit / 8] >> (bit % 8) & 1 == 1 {
                take(offset, bit % 8, format!("the field {:?} from {}", f.label, f.offset));
            }
        }
    }
    for (offset, bit) in switches() {
        take(offset, bit, "a switch".into());
    }
}

#[test]
fn a_number_is_written_where_it_is_read() {
    let before = later();
    for f in fields().filter(|f| matches!(f.kind, Kind::Number | Kind::Float | Kind::Code(_))) {
        for i in [0, f.rows[0].0 - 1] {
            for v in [0, 1, f.max] {
                let mut s = before.clone();
                assert_eq!(f.write(&mut s, i, v), Ok(v));
                assert_eq!(f.read(&s, i), v, "{} from {}", f.label, f.offset);
                assert!(changed(&before, &s).iter().all(|b| (f.at(i)..f.at(i) + f.size).contains(b)));
            }
            assert_eq!(f.write(&mut before.clone(), i, u32::MAX), Ok(f.highest), "it stops at the limit");
        }
    }
}

/// The generated tables have offsets of their own, which have to agree.
#[test]
fn the_generated_tables_are_in_the_same_place() {
    let counters: Vec<usize> = flags::OVERDRIVE_MODE_COUNTERS.iter().map(|c| c.offset).collect();
    assert!((0..20).all(|mode| counters.contains(&MODE_COUNTERS.at_place(0, mode))) && counters.len() == 20);
    // `bits` fails if a flag is outside its field.
    assert_eq!([ABILITIES, MODES_LEARNED].map(|f| f.bits().iter().map(|b| b.count_ones()).sum::<u32>()), [95, 20]);
    assert_eq!(CAPTURED.span(), 16972..17076);
}

/// The list of changes knows every field, so a change to one always has a name.
#[test]
fn every_edited_field_is_listed_when_it_changes() {
    let mut before = later();
    // The quantity of an empty slot means nothing.
    before.set(ITEM_CODES.span().end - 2, &[0, 0x20]).unwrap();
    let last = |f: &Field| f.offsets().last().unwrap();
    for f in fields().filter(|f| f.role == Role::Edited) {
        for at in [f.offset, last(f)] {
            let mut after = before.clone();
            // The name's mark for the default name isn't shown.
            let bits = if f.kind == Kind::Text { vec![1] } else { f.bits() };
            after.bytes_mut()[at..].iter_mut().zip(bits).for_each(|(byte, bits)| *byte ^= bits);
            let c = changes::between(&before, &after, &[]).unwrap();
            let (text, names) = (c.text(), c.names(usize::MAX));
            assert!(!text.is_empty() && !text.contains("other changes") && !text.contains("unmapped"), "{:?} at {at}: {text}", f.label);
            assert!(names.iter().all(|(area, name)| area.ends_with("name") || !name.is_empty()), "{at} has no label: {names:?}");
        }
    }
}
