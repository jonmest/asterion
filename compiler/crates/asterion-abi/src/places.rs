//! The way from a variable to an array inside of it, in one word, for `ast_empty_place`.
//!
//! Before a function changes an array in place, that one takes the reference to the array out of the
//! place that the way leads to from an object, and puts an empty array there, if nothing else refers
//! to what is on the way. The caller refers to the array as well, and then replaces what is on the
//! way.

/// A step on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceStep {
    /// Into the cell of a variable that closures or clauses share. Others may refer to the cell.
    Cell,
    /// To a field of a record.
    Field(u32),
    /// To an element of an array, at the position that is given beside the word.
    Element,
}

/// The byte for `Cell`. A field has the byte of its position plus one, and 0 ends the way.
const CELL: u8 = 255;
/// The byte for `Element`.
const ELEMENT: u8 = 254;

impl PlaceStep {
    /// The word for a way, whose first step is its lowest byte, or `None` if it does not fit.
    #[must_use]
    pub fn path(steps: &[PlaceStep]) -> Option<u64> {
        let mut bytes = [0; 8];
        if steps.len() > bytes.len() {
            return None;
        }
        for (byte, step) in bytes.iter_mut().zip(steps) {
            *byte = match *step {
                PlaceStep::Cell => CELL,
                PlaceStep::Element => ELEMENT,
                PlaceStep::Field(field) => {
                    let byte = u8::try_from(field).ok()?.checked_add(1)?;
                    (byte < ELEMENT).then_some(byte)?
                }
            };
        }
        Some(u64::from_le_bytes(bytes))
    }

    /// The first step of a way and the word for the rest of it, or `None` at its end.
    #[must_use]
    pub fn first(path: u64) -> Option<(PlaceStep, u64)> {
        let [first, ..] = path.to_le_bytes();
        let step = match first {
            0 => return None,
            CELL => PlaceStep::Cell,
            ELEMENT => PlaceStep::Element,
            field => PlaceStep::Field(u32::from(field) - 1),
        };
        Some((step, path >> 8))
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::PlaceStep;

    // [EXP-07]
    #[test]
    fn a_way_is_read_back_step_by_step_and_a_long_one_has_no_word() {
        let steps = [
            PlaceStep::Cell,
            PlaceStep::Field(0),
            PlaceStep::Element,
            PlaceStep::Field(252),
        ];
        let first = PlaceStep::path(&steps).and_then(PlaceStep::first);
        let read = iter::successors(first, |(_, rest)| PlaceStep::first(*rest));
        let read: Vec<PlaceStep> = read.map(|(step, _)| step).collect();
        assert_eq!(read, steps);
        assert_eq!(PlaceStep::path(&[PlaceStep::Field(253)]), None);
        assert_eq!(PlaceStep::path(&[PlaceStep::Element; 9]), None);
    }
}
