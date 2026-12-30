//! Where the locals of a function are at home: the innermost block with everything that names them.
//!
//! What a walk over the function knows about a local changes nothing outside of its home, or after the last
//! statement there that names it. So then the walk can take back what it knew at the start. Without this, each
//! arm of a long `match` carries along what was done to the locals of all arms before it, and comparing the
//! arms takes a time that grows with the square of their number.

use std::collections::BTreeMap;
use std::{iter, ptr};

use crate::blocks;
use crate::tree::{Block, Class, Function, Local, LocalId};

/// A local that is at home in a block, with the positions of the first and the last statement of the block that name it
/// or have a block inside that does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stay {
    /// The local.
    pub local: LocalId,
    /// The position of the first statement.
    pub first: usize,
    /// The position of the last one.
    pub last: usize,
}

/// The locals that are at home in each block of a function.
#[derive(Debug, Default)]
pub struct Homes {
    /// By the address of the block, which stays the same while the function is borrowed. The order of the
    /// addresses decides nothing.
    locals: BTreeMap<*const Block, Vec<Stay>>,
}

/// A block, on the way to its place in the function.
struct Inside<'code> {
    block: &'code Block,
    /// The position of the block around it, and that of the statement there that it is in.
    around: usize,
    statement: usize,
    depth: usize,
}

impl Homes {
    /// The homes of all locals that are not parameters.
    #[must_use]
    pub fn of(function: &Function) -> Homes {
        let mut finder = Finder {
            locals: &function.locals,
            blocks: Vec::new(),
            homes: BTreeMap::new(),
        };
        finder.block(&function.body, None);
        let mut locals: BTreeMap<*const Block, Vec<Stay>> = BTreeMap::new();
        for (local, home) in &finder.homes {
            if !function.parameters.contains(local)
                && let Some(block) = finder.blocks.get(home.block)
            {
                let all = locals.entry(ptr::from_ref(block.block)).or_default();
                all.push(Stay {
                    local: *local,
                    first: home.first,
                    last: home.last,
                });
            }
        }
        for all in locals.values_mut() {
            all.sort_by_key(|stay| stay.first);
        }
        Homes { locals }
    }

    /// The locals that are at home in a block of the function, in the order in which it names them.
    #[must_use]
    pub fn in_block(&self, block: &Block) -> &[Stay] {
        let found = self.locals.get(&ptr::from_ref(block));
        found.map_or(&[], Vec::as_slice)
    }
}

struct Finder<'code> {
    locals: &'code [Local],
    blocks: Vec<Inside<'code>>,
    /// The position of the innermost block with all that was seen of each local.
    homes: BTreeMap<LocalId, Place>,
}

/// Some statements in a block.
#[derive(Clone, Copy)]
struct Place {
    /// The position of the block.
    block: usize,
    first: usize,
    last: usize,
}

impl<'code> Finder<'code> {
    fn block(&mut self, block: &'code Block, around: Option<Place>) {
        let here = self.blocks.len();
        self.blocks.push(Inside {
            block,
            around: around.map_or(0, |around| around.block),
            statement: around.map_or(0, |around| around.first),
            depth: around.map_or(0, |around| self.depth(around.block) + 1),
        });
        for (position, statement) in block.0.iter().enumerate() {
            let here = Place {
                block: here,
                first: position,
                last: position,
            };
            let named = blocks::locals_of(statement).into_iter();
            let named: Vec<LocalId> = named.flat_map(|local| self.with_types(local)).collect();
            for local in named {
                let home = self.homes.get(&local).copied();
                let home = home.map_or(here, |home| self.around_both(home, here));
                self.homes.insert(local, home);
            }
            for inner in blocks::inner_blocks(statement) {
                self.block(inner, Some(here));
            }
        }
    }

    /// A local, and the word that says whether it holds objects, which each change of its count reads.
    fn with_types(&self, local: LocalId) -> impl Iterator<Item = LocalId> + use<> {
        let position = usize::try_from(local.0).ok();
        let class = position
            .and_then(|position| self.locals.get(position))
            .map(|local| local.class);
        let types = match class {
            Some(Class::Unknown { types, .. }) => Some(types),
            Some(Class::Number | Class::Object) | None => None,
        };
        iter::once(local).chain(types)
    }

    fn depth(&self, block: usize) -> usize {
        self.blocks.get(block).map_or(0, |block| block.depth)
    }

    /// The statements around two places in the innermost block around both.
    fn around_both(&self, one: Place, other: Place) -> Place {
        let (mut one, mut other) = (one, other);
        while one.block != other.block {
            let is_deeper = self.depth(one.block) >= self.depth(other.block);
            let is_higher = self.depth(other.block) >= self.depth(one.block);
            if is_deeper {
                one = self.outside(one);
            }
            if is_higher {
                other = self.outside(other);
            }
        }
        Place {
            block: one.block,
            first: one.first.min(other.first),
            last: one.last.max(other.last),
        }
    }

    /// The statement that a block is in.
    fn outside(&self, place: Place) -> Place {
        let block = self.blocks.get(place.block);
        let statement = block.map_or(0, |block| block.statement);
        Place {
            block: block.map_or(0, |block| block.around),
            first: statement,
            last: statement,
        }
    }
}
