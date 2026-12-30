//! Files and declarations (section 2).

mod declarations;
mod imports;
mod traits;
mod type_declaration;

pub(crate) use declarations::{
    Body, at_item, function, generics, item, members, signature, visibility,
};
