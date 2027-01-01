//! How values look in memory.
//!
//! Every value is one word of 8 bytes: a number, or the address of an object. An object starts
//! with one word that holds its reference count in the high 32 bits and its shape in the low 32
//! bits: the kind, the variant, the number of fields, and the mask for its first four fields.
//! Objects with more than [`MAX_FIELDS`] fields keep a word with their full shape before the
//! header. Text and arrays keep a shape word and a length after the header.

/// The size of a value, in bytes.
pub const WORD: i32 = 8;

/// Where the word with the count and the shape of an object is.
pub const HEADER: i32 = 0;

/// Where the reference count of an object is within its header. It is positive while one task
/// owns the object, and changes without atomic operations then. It is negative after the object was
/// handed to another task: `-n` means `n` references, which change with atomic operations. It is
/// [`STATIC`] for objects that are never freed, such as text written in the program.
pub const COUNT: i32 = 4;

/// The reference count of objects that are never freed.
pub const STATIC: i64 = 0;

/// The largest count of an object that one task owns. An object whose count reaches it, or whose
/// shared count reaches the smallest 32-bit number, stays for ever.
pub const MOST_REFERENCES: i64 = 0x7fff_ffff;

/// Where the mask of an object with fields is: the low part of its header word. Bit `28 + i` is
/// set if field `i` (up to [`HEADER_MASKED`]) holds an object. An object with more fields has a
/// mask word after its fields for each group of [`MASKED`] fields from field
/// [`HEADER_MASKED`] on, where [`mask_offset`] says.
pub const HEADER_MASKED: u32 = 4;

/// How many fields a mask word after the header stands for.
pub const MASKED: u32 = u64::BITS;

/// How many fields an object can have without a word for its full shape before the header.
pub const MAX_FIELDS: u32 = (1 << 9) - 1;

/// Where the variant starts in a header word.
pub const TAG_SHIFT: u32 = 3;

/// The high bit of the bytes that compiled code passes to allocate a wide object: its full shape
/// is in the word before its header.
pub const WIDE_ALLOC: u64 = 1 << 63;

/// Where the shape of text or an array is: see [`Shape`].
pub const SHAPE: i32 = 8;

/// Where the length of text, in bytes, or of an array, in elements, is.
pub const LENGTH: i32 = 16;

/// Where the first field is. Field `i` is at `FIELDS + i * WORD`.
pub const FIELDS: i32 = 8;

/// Where the bytes of text start.
pub const TEXT_BYTES: i32 = 24;

/// Where an array has the address of its first element (decision 0121). It does not change while a
/// program has the array, except when a part that only its caller has becomes shorter in place
/// (`parts::less_of`). Compiled code reads the word again after a call that can change an array.
pub const ELEMENTS: i32 = 24;

/// In a word that says of several types whether their values are objects, bit `i` is that of type `i`, and the bit this
/// many places above it says whether something in its values is closed as soon as nobody has them any more, such as a
/// file (decision 0121). So one word can have this many types.
pub const CLOSES: u32 = 32;

/// Where the elements of a new array start, which are behind the address in the same object.
pub const OWN_ELEMENTS: i32 = 32;

/// The bit of the shape of an array that is a secret: its memory is overwritten when it is freed.
pub const ARRAY_SECRET: u64 = 1 << 16;
/// The bit of the shape of an array that is a part of another array.
pub const ARRAY_PART: u64 = 1 << 17;
/// The bit of the shape of an array that has the word that counts the places behind its elements.
pub const ARRAY_GROWN: u64 = 1 << 18;
/// The bit of the shape of an array behind whose elements somebody took places.
pub const ARRAY_TAKEN: u64 = 1 << 19;
/// The bit of the shape of an array whose elements take two words each.
pub const ARRAY_WIDE: u64 = 1 << 20;
/// The bits of the shape of an array that stop it from changing in place at once: it is a part of another
/// array, or somebody took places behind its elements.
pub const ARRAY_LOCKED: u64 = ARRAY_PART | ARRAY_TAKEN;

/// How many mask words an object with this many fields has after its fields.
#[must_use]
pub const fn mask_words(fields: u32) -> u32 {
    if fields <= HEADER_MASKED {
        0
    } else {
        (fields - HEADER_MASKED).div_ceil(MASKED)
    }
}

/// How many words an object with this many fields has: its header, its fields, and the masks after
/// them. A wide object has one more word before the header, which [`WIDE_ALLOC`] reserves.
#[must_use]
pub const fn words_of(fields: u32) -> u32 {
    fields.saturating_add(1).saturating_add(mask_words(fields))
}

/// The bytes of an object with this many fields, without the word before the header of a wide
/// object.
#[must_use]
pub fn bytes_of(fields: u32) -> u64 {
    let masks = if fields <= HEADER_MASKED {
        0
    } else {
        (u64::from(fields) - u64::from(HEADER_MASKED) + u64::from(MASKED - 1)) / u64::from(MASKED)
    };
    (u64::from(fields) + 1 + masks) * u64::from(WORD.unsigned_abs())
}

/// The bytes to ask for an object with this many fields, with [`WIDE_ALLOC`] set when the object
/// needs a word before its header.
#[must_use]
pub fn allocation_bytes(fields: u32) -> u64 {
    let bytes = bytes_of(fields);
    if fields > MAX_FIELDS {
        bytes | WIDE_ALLOC
    } else {
        bytes
    }
}

/// Where the mask word that has the bit of field `field` is, in an object with `fields` fields.
/// `None` if `field` is not a field of the object, or if that is further than an object can reach.
/// For the first [`HEADER_MASKED`] fields the word is the header at offset zero; use [`mask_bit`]
/// for the bit.
#[must_use]
pub fn mask_offset(fields: u32, field: u32) -> Option<i32> {
    if field >= fields {
        return None;
    }
    if field < HEADER_MASKED {
        return Some(HEADER);
    }
    let group = (field - HEADER_MASKED) / MASKED;
    let word = 1_u32.checked_add(fields)?.checked_add(group)?;
    i32::try_from(word).ok()?.checked_mul(WORD)
}

/// The position of the bit of field `field` within its mask word.
#[must_use]
pub const fn mask_bit(field: u32) -> u32 {
    if field < HEADER_MASKED {
        28 + field
    } else {
        (field - HEADER_MASKED) % MASKED
    }
}

/// The low word of the header of an object with this shape and mask. The high word is the count.
#[must_use]
pub fn header_word(shape: Shape, mask: u32) -> u64 {
    shape.kind.code()
        | (u64::from(shape.tag) << 3)
        | (u64::from(shape.fields) << 19)
        | (u64::from(mask & 0xf) << 28)
}

/// The low word of the header of a wide object, whose kind is seven and whose full shape is
/// before its header.
#[must_use]
pub fn wide_header_word(shape: Shape, mask: u32) -> u64 {
    7 | (u64::from(shape.tag) << 3) | (u64::from(mask & 0xf) << 28)
}

/// The kind code in the low bits of a header word. Seven means a wide object of fields, closure,
/// or runtime library kind, whose full shape is before the header.
#[must_use]
pub const fn header_kind(word: u64) -> u64 {
    word & 0x7
}

/// The position of the variant in a header word.
#[must_use]
pub fn header_tag(word: u64) -> u16 {
    u16::try_from((word >> 3) & 0xffff).unwrap_or(0)
}

/// The number of fields in a compact header word.
#[must_use]
pub fn header_fields(word: u64) -> u32 {
    u32::try_from((word >> 19) & 0x1ff).unwrap_or(0)
}

/// The mask of the first [`HEADER_MASKED`] fields in a header word.
#[must_use]
pub fn header_mask(word: u64) -> u32 {
    u32::try_from((word >> 28) & 0xf).unwrap_or(0)
}

/// The reference count in a header word.
#[must_use]
pub fn header_count(word: u64) -> i64 {
    let high = u32::try_from(word >> 32).unwrap_or(0);
    i64::from(i32::from_ne_bytes(high.to_ne_bytes()))
}

/// The header word with this reference count.
#[must_use]
pub fn with_count(word: u64, count: i64) -> u64 {
    let low = word & 0xffff_ffff;
    let count = i32::try_from(count).unwrap_or(if count < 0 { i32::MIN } else { i32::MAX });
    let high = u64::from(count.cast_unsigned()) << 32;
    low | high
}

/// The tag of the object of a handler of `Async` that the runtime library answers itself: that of
/// `main`, or of `async.simulated`. Its one field is the closure of `sleep`, which has the number of
/// the scheduler of `async.simulated` as its second field (EFF-21, EFF-24).
pub const SYSTEM_ASYNC: u16 = 0xa5;

/// The tag of an object of handlers, and of a handler. Each of its fields is 0 or the address of an
/// object, also one that the mask does not mark: the object does not count the handlers around it,
/// because they live longer. A task that gets the object reaches them all the same, so sharing it
/// shares them too (EFF-32).
pub const HANDLERS: u16 = u16::MAX;

/// What kind of object a shape describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A record, a variant, a tuple, or the functions of an implementation.
    Fields,
    /// A function with the values that it captured. Field 0 is the address of its code, and the
    /// mask never marks it.
    Closure,
    /// Text in UTF-8.
    Text,
    /// An array whose elements are numbers.
    Numbers,
    /// An array whose elements are objects.
    Objects,
    /// A value of the runtime library, such as a task or a channel: two fields, numbers that only
    /// the runtime library reads. It lets go of what the value holds when the object is freed.
    Native,
}

impl Kind {
    /// The number that stands for the kind in the shape word.
    #[must_use]
    pub fn code(self) -> u64 {
        match self {
            Kind::Fields => 1,
            Kind::Closure => 2,
            Kind::Text => 3,
            Kind::Numbers => 4,
            Kind::Objects => 5,
            Kind::Native => 6,
        }
    }

    /// The kind with this number.
    #[must_use]
    pub fn from_code(code: u64) -> Option<Kind> {
        match code {
            1 => Some(Kind::Fields),
            2 => Some(Kind::Closure),
            3 => Some(Kind::Text),
            4 => Some(Kind::Numbers),
            5 => Some(Kind::Objects),
            6 => Some(Kind::Native),
            _ => None,
        }
    }
}

/// The second word of an object: its kind in bits 0 to 7, the number of its variant in bits 16 to
/// 31, and the number of its fields, or the room of an array, in bits 32 to 63.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    /// What kind of object it is.
    pub kind: Kind,
    /// The position of the variant in its type, counted from zero, or zero.
    pub tag: u16,
    /// How many fields it has. Zero for text. For an array, how many elements it has room for,
    /// which is at least its length.
    pub fields: u32,
}

impl Shape {
    /// The shape of text or an array as one word.
    #[must_use]
    pub fn legacy_word(self) -> u64 {
        self.kind.code() | (u64::from(self.tag) << 16) | (u64::from(self.fields) << 32)
    }

    /// The shape of text or an array in a word, if its kind is known.
    #[must_use]
    pub fn from_legacy(word: u64) -> Option<Shape> {
        let kind = Kind::from_code(word & 0xff)?;
        let tag = u16::try_from((word >> 16) & 0xffff).ok()?;
        let fields = u32::try_from(word >> 32).ok()?;
        Some(Shape { kind, tag, fields })
    }
}

/// How a closure that compares two values does it. It is the tag of the shape of the closure, which is
/// zero for all others. So the runtime library compares numbers and texts itself when it sorts an array
/// or looks for a key, and calls only what a program wrote (decision 0079).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The closure has to be called.
    Called,
    /// As numbers with a sign.
    Signed,
    /// As numbers without a sign, which characters and `Bool` are too.
    Unsigned,
    /// As `f64`.
    Double,
    /// As texts.
    Text,
    /// As `f32`.
    Single,
}

impl Order {
    /// All of them, in the order of their tags.
    pub const ALL: [Order; 6] = [
        Order::Called,
        Order::Signed,
        Order::Unsigned,
        Order::Double,
        Order::Text,
        Order::Single,
    ];

    /// The tag of a closure that compares in this way.
    #[must_use]
    pub fn tag(self) -> u16 {
        let position = Order::ALL.iter().position(|other| *other == self);
        position.map_or(0, |position| u16::try_from(position).unwrap_or_default())
    }

    /// How a closure with this tag compares.
    #[must_use]
    pub fn from_tag(tag: u64) -> Order {
        let found = usize::try_from(tag)
            .ok()
            .and_then(|tag| Order::ALL.get(tag));
        found.copied().unwrap_or(Order::Called)
    }
}

/// The largest tag of an [`Order`]. The order of the keys of a map is such a tag, or the address of an object, which
/// is larger: one that describes the order (below), or the evidence for `Ord` (decision 0115).
pub const LAST_ORDER_TAG: u64 = 5;

/// The tag of an object that describes the order of a record, a tuple, or a variant (decision 0129). Its first field
/// is the number that the hash starts with, or 0 if it starts with that of the first part. The others are the orders
/// of the parts, one after the other. Each is what the order of the keys of a map can be, but never evidence.
pub const ORDER_OF_PARTS: u16 = 0xd0;

/// The tag of an object that describes the order of a type with variants. Its fields are the orders of the parts of
/// each variant.
pub const ORDER_OF_VARIANTS: u16 = 0xd1;

/// The tag of an object that describes the order of arrays. Its field is the order of the elements.
pub const ORDER_OF_ARRAY: u16 = 0xd2;

/// The tag of an object that describes the order of a flat record or tuple whose value is one word: the word itself is
/// the part. Its first field is the number that the hash starts with, and its second the order of the part.
pub const ORDER_OF_FLAT: u16 = 0xd4;

/// The tag of an object that describes the order of a flat record or tuple whose value is two words. Its first field
/// is the number that the hash starts with, its second the order of the first word, and its third the order of the
/// second word.
pub const ORDER_OF_FLAT2: u16 = 0xd5;

/// The tag of evidence for `Ord` whose last field is the order, because the runtime library can follow it.
pub const WITH_ORDER: u16 = 0xd3;

/// What stands in place of the position of `compare` in evidence, where the runtime library gets the order itself and
/// not a function (`ast_array_sort_by`).
pub const ORDER_ITSELF: u64 = 0xffff;

/// How many fields the record of a `Map` has (decision 0115). All are 0 in one without entries but the first, which is its
/// root. The compiler makes that one, and the runtime library knows by this number that a map is no `SortedMap`.
pub const MAP_FIELDS: u32 = 5;

/// The field of a loop over a `Map` that says how many entries it has at the moment (decision 0115). The field before
/// it is the address of the first key, as that of the first element of an array, so entries are read as elements are.
pub const WALK_COUNT: u32 = 0;
/// The field that says how many entries come after those that the loop has.
pub const WALK_LEFT: u32 = 1;
/// The field of the first key, if the loop has its entries itself and not from an array of the map. The value is in the next
/// field, and then comes the second key. The word at [`ELEMENTS`] has the address of the first entry.
pub const WALK_START: u32 = 6;

/// Where the evidence for `Ord` has its function `compare`, and the one for the hash. The compiler checks that
/// the standard library declares them so.
pub const ORD_COMPARE: u32 = 0;
/// See [`ORD_COMPARE`].
pub const ORD_HASH: u32 = 1;

/// The position of the variant `Greater` of `Ordering`. `Equal` is the one before it. The compiler checks this
/// as well.
pub const GREATER: u64 = 2;

/// A type of numbers, as the runtime library knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberType {
    /// `i8`
    I8,
    /// `i16`
    I16,
    /// `i32`
    I32,
    /// `i64`
    I64,
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `u64`
    U64,
    /// `usize`, which holds 0 to 2^53 - 1 on every target (TYP-45).
    Usize,
    /// `f32`
    F32,
    /// `f64`
    F64,
}

impl NumberType {
    /// All types, in the order of their codes.
    pub const ALL: [NumberType; 11] = [
        NumberType::I8,
        NumberType::I16,
        NumberType::I32,
        NumberType::I64,
        NumberType::U8,
        NumberType::U16,
        NumberType::U32,
        NumberType::U64,
        NumberType::Usize,
        NumberType::F32,
        NumberType::F64,
    ];

    /// The number that the code passes for the type.
    #[must_use]
    pub fn code(self) -> u64 {
        let position = NumberType::ALL.iter().position(|other| *other == self);
        position.map_or(0, |position| u64::try_from(position).unwrap_or_default())
    }

    /// The type with this code.
    #[must_use]
    pub fn from_code(code: u64) -> Option<NumberType> {
        NumberType::ALL.get(usize::try_from(code).ok()?).copied()
    }

    /// Whether it is `f32` or `f64`, whose arithmetic never panics.
    #[must_use]
    pub fn is_float(self) -> bool {
        matches!(self, NumberType::F32 | NumberType::F64)
    }

    /// Its smallest and its largest value, if it is a type for whole numbers.
    #[must_use]
    pub fn range(self) -> Option<(i128, i128)> {
        Some(match self {
            NumberType::I8 => (i8::MIN.into(), i8::MAX.into()),
            NumberType::I16 => (i16::MIN.into(), i16::MAX.into()),
            NumberType::I32 => (i32::MIN.into(), i32::MAX.into()),
            NumberType::I64 => (i64::MIN.into(), i64::MAX.into()),
            NumberType::U8 => (0, u8::MAX.into()),
            NumberType::U16 => (0, u16::MAX.into()),
            NumberType::U32 => (0, u32::MAX.into()),
            NumberType::U64 => (0, u64::MAX.into()),
            NumberType::Usize => (0, (1 << 53) - 1),
            NumberType::F32 | NumberType::F64 => return None,
        })
    }

    /// Its name in the language.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            NumberType::I8 => "i8",
            NumberType::I16 => "i16",
            NumberType::I32 => "i32",
            NumberType::I64 => "i64",
            NumberType::U8 => "u8",
            NumberType::U16 => "u16",
            NumberType::U32 => "u32",
            NumberType::U64 => "u64",
            NumberType::Usize => "usize",
            NumberType::F32 => "f32",
            NumberType::F64 => "f64",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FIELDS, HEADER, Kind, LAST_ORDER_TAG, NumberType, Order, Shape, bytes_of, header_fields,
        header_kind, header_mask, header_tag, header_word, mask_bit, mask_offset, wide_header_word,
        words_of,
    };

    #[test]
    fn number_types_survive_their_codes() {
        for number in NumberType::ALL {
            assert_eq!(NumberType::from_code(number.code()), Some(number));
        }
    }

    // [TYP-91]
    #[test]
    fn every_order_has_a_tag_that_is_no_address() {
        assert_eq!(
            Order::ALL.last().map(|last| u64::from(last.tag())),
            Some(LAST_ORDER_TAG)
        );
    }

    #[test]
    fn a_legacy_shape_survives_its_word() {
        let shape = Shape {
            kind: Kind::Text,
            tag: 7,
            fields: 3,
        };
        assert_eq!(Shape::from_legacy(shape.legacy_word()), Some(shape));
    }

    #[test]
    fn a_header_survives_its_word_and_marks_a_wide_object() {
        let shape = Shape {
            kind: Kind::Closure,
            tag: 7,
            fields: 3,
        };
        let word = header_word(shape, 0b1010);
        assert_eq!(header_kind(word), Kind::Closure.code());
        assert_eq!(header_tag(word), 7);
        assert_eq!(header_fields(word), 3);
        assert_eq!(header_mask(word), 0b1010);
        let wide = wide_header_word(shape, 0b0011);
        assert_eq!(header_kind(wide), 7);
        assert_eq!(header_tag(wide), 7);
        assert_eq!(header_mask(wide), 0b0011);
    }

    // [ARC-18]
    #[test]
    fn the_masks_of_many_fields_are_after_the_fields() {
        assert_eq!(
            [0, 1, 4, 5, 68, 69, 511].map(words_of),
            [1, 2, 5, 7, 70, 72, 520]
        );
        assert_eq!([0, 1, 4, 68].map(bytes_of), [8, 16, 40, 560]);
        assert_eq!(mask_offset(5, 0), Some(HEADER));
        assert_eq!(mask_offset(5, 3), Some(HEADER));
        assert_eq!(mask_offset(5, 4), Some(FIELDS + 5 * 8));
        assert_eq!(mask_offset(68, 67), Some(FIELDS + 68 * 8));
        assert_eq!(mask_offset(129, 128), Some(FIELDS + 130 * 8));
        assert_eq!(mask_offset(4, 4), None);
        assert_eq!(mask_offset(5, 5), None);
        assert_eq!(mask_offset(0, 0), None);
        assert_eq!(mask_offset(u32::MAX, 4), None);
        assert_eq!([0, 3, 4, 67, 68].map(mask_bit), [28, 31, 0, 63, 0]);
    }
}
