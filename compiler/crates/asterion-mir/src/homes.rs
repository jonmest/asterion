//! Where the locals of a function are at home: the innermost block with everything that names them.
//!
//! What a walk over the function knows about a local changes nothing outside of its home. So when the
//! walk leaves that block, it can take back what it knew at the start. Without this, each arm of a long
//! `match` carries along what was done to the locals of all arms before it, and comparing the arms takes
//! a time that grows with the square of their number.

use std::collections::BTreeMap;
use std::ptr;

use crate::blocks;
use crate::tree::{Block, Function, LocalId};

/// The locals that are at home in each block of a function.
#[derive(Debug, Default)]
pub struct Homes {
    /// By the address of the block, which stays the same while the function is borrowed. The order of the
    /// addresses decides nothing.
    locals: BTreeMap<*const Block, Vec<LocalId>>,
}

/// A block, on the way to its place in the function.
struct Inside<'code> {
    block: &'code Block,
    /// The position of the block around it.
    around: usize,
    depth: usize,
}

impl Homes {
    /// The homes of all locals that are not parameters.
    #[must_use]
    pub fn of(function: &Function) -> Homes {
        let mut finder = Finder {
            blocks: Vec::new(),
            homes: BTreeMap::new(),
        };
        finder.block(&function.body, 0, 0);
        let mut locals: BTreeMap<*const Block, Vec<LocalId>> = BTreeMap::new();
        for (local, home) in &finder.homes {
            if !function.parameters.contains(local)
                && let Some(home) = finder.blocks.get(*home)
            {
                let all = locals.entry(ptr::from_ref(home.block)).or_default();
                all.push(*local);
            }
        }
        Homes { locals }
    }

    /// The locals that are at home in a block of the function, in the order of their numbers.
    #[must_use]
    pub fn in_block(&self, block: &Block) -> &[LocalId] {
        let found = self.locals.get(&ptr::from_ref(block));
        found.map_or(&[], Vec::as_slice)
    }
}

struct Finder<'code> {
    blocks: Vec<Inside<'code>>,
    /// The position of the innermost block with all that was seen of each local.
    homes: BTreeMap<LocalId, usize>,
}

impl<'code> Finder<'code> {
    fn block(&mut self, block: &'code Block, around: usize, depth: usize) {
        let here = self.blocks.len();
        self.blocks.push(Inside {
            block,
            around,
            depth,
        });
        for statement in &block.0 {
            for local in blocks::locals_of(statement) {
                let home = self.homes.get(&local).copied();
                let home = home.map_or(here, |home| self.around_both(home, here));
                self.homes.insert(local, home);
            }
            for inner in blocks::inner_blocks(statement) {
                self.block(inner, here, depth + 1);
            }
        }
    }

    /// The innermost block around two blocks, or one of them if it is around the other.
    fn around_both(&self, one: usize, other: usize) -> usize {
        let (mut one, mut other) = (one, other);
        while one != other {
            let (Some(left), Some(right)) = (self.blocks.get(one), self.blocks.get(other)) else {
                return 0;
            };
            if left.depth >= right.depth {
                one = left.around;
            }
            if right.depth >= left.depth {
                other = right.around;
            }
        }
        one
    }
}
