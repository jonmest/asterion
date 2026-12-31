//! How many type parameters the same code can see.

use asterion_abi::CLOSES;
use asterion_mir::{Block, Function, Statement, Value, blocks};

use crate::problem::{Feature, Lowered, Problem};

/// Reports code with more type parameters than a word about types has bits for. Without this, it would read the bits of
/// other types, and take a number for an address.
pub(crate) fn check_types(code: &str, count: usize) -> Lowered<()> {
    // Each type has two bits in the word, and the second one is this many places above the first.
    if u32::try_from(count).is_ok_and(|count| count <= CLOSES) {
        return Ok(());
    }
    Err(Problem::NotYet(Feature::ManyTypeParameters {
        code: code.to_owned(),
        count,
        most: CLOSES,
    }))
}

/// [`check_types`] for all words about types in finished functions. Many places make such a word: for calls, for
/// evidence, for operations of effects, and for the clauses of a `handle`. All of them end up here.
pub(crate) fn check_words(functions: &[Function]) -> Lowered<()> {
    for function in functions {
        check_block(&function.name, &function.body)?;
    }
    Ok(())
}

fn check_block(name: &str, Block(statements): &Block) -> Lowered<()> {
    for statement in statements {
        if let Statement::Let(_, Value::Types(bits)) = statement {
            check_types(name, bits.len())?;
        }
        for inner in blocks::inner_blocks(statement) {
            check_block(name, inner)?;
        }
    }
    Ok(())
}
