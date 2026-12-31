//! Where a loop is, in the lines of 32 bytes that the processor fetches. Cranelift places no loop,
//! and the same loop runs at very different speeds at different places: the same instructions
//! take 0.25 s or 0.94 s. A function with a loop gets no-operation instructions in front of its
//! code, as many as put the loop at a place where it runs fast, so that its speed does not depend
//! on the bytes before it.
//!
//! Some processors that Intel made (Skylake and its relatives, with the update of their microcode
//! that took away an error) do not keep a jump in the memory of decoded code if the jump, or the
//! compare that it is joined with, crosses the end of a line of 32 bytes, or ends at it. Such a
//! loop is decoded again in every round. Cranelift joins no jumps and chooses no places, so this
//! is how the loop is placed: of the 32 places that the code can have in a line, the first one
//! with the fewest such jumps in the blocks of the loop.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use cranelift_codegen::CompiledCode;

/// The size of a line, in bytes.
const LINE: usize = 32;

/// How many bytes of no-operation instructions go before the code, so that the innermost loop of
/// it has the fewest jumps that the processor decodes slowly. None if it has no loop. Constants
/// that the code has keep their alignment.
pub(super) fn alignment_lead(code: &CompiledCode) -> u32 {
    let bytes = code.code_buffer();
    let mut starts: Vec<usize> = code
        .bb_starts
        .iter()
        .filter_map(|start| usize::try_from(*start).ok())
        .collect();
    starts.sort_unstable();
    starts.dedup();
    let Some(blocks) = innermost_loop(&edges(bytes, &starts)) else {
        return 0;
    };
    let ranges: Vec<Range<usize>> = blocks
        .iter()
        .map(|start| {
            let after = starts.partition_point(|other| other <= start);
            *start..starts.get(after).copied().unwrap_or(bytes.len())
        })
        .collect();
    let step = usize::try_from(code.buffer.alignment.max(1)).unwrap_or(1);
    let lead = (0..LINE).step_by(step).min_by_key(|lead| {
        let slow: usize = ranges
            .iter()
            .map(|part| slow_jumps(bytes, part.clone(), *lead))
            .sum();
        (slow, *lead)
    });
    u32::try_from(lead.unwrap_or_default()).unwrap_or_default()
}

/// The jumps between blocks, as pairs of where the block with the jump starts and where the
/// block that it goes to does, read from the bytes of the code: Cranelift lists the edges too, but
/// not the blocks that it left without code, and its numbers do not fit what is in the bytes.
fn edges(code: &[u8], starts: &[usize]) -> Vec<(usize, usize)> {
    let mut edges = Vec::new();
    for (position, start) in starts.iter().enumerate() {
        let from = *start;
        let end = starts.get(position + 1).copied().unwrap_or(code.len());
        let mut falls_through = true;
        for at in from..end {
            let Some((length, always)) = jump_at(code, at) else {
                continue;
            };
            let displacement = code
                .get(at + length - 4..at + length)
                .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok().map(i32::from_le_bytes));
            let target = displacement.and_then(|displacement| {
                let end = i64::try_from(at + length).ok()?;
                usize::try_from(end + i64::from(displacement)).ok()
            });
            if let Some(target) = target.filter(|target| starts.binary_search(target).is_ok()) {
                edges.push((*start, target));
            }
            falls_through = !always || at + length < end;
        }
        let returns = code
            .get(..end)
            .is_some_and(|code| code.ends_with(&[0xc3]) || code.ends_with(&[0x0f, 0x0b]));
        if let (true, false, Some(next)) = (falls_through, returns, starts.get(position + 1)) {
            edges.push((*start, *next));
        }
    }
    edges
}

/// The length of the jump that starts at a place, and whether it is always taken: `0f 8x` and
/// `e9` with a distance of 4 bytes, the only ones that Cranelift writes.
fn jump_at(code: &[u8], at: usize) -> Option<(usize, bool)> {
    match (code.get(at), code.get(at + 1)) {
        (Some(0x0f), Some(0x80..=0x8f)) => Some((6, false)),
        (Some(0xe9), _) => Some((5, true)),
        _ => None,
    }
}

/// How many jumps in a part of the code the processor decodes slowly, when the code starts
/// `lead` bytes into a line: a jump that crosses the end of a line, or ends at it. The jumps are
/// found by their bytes, `0f 8x` and `e9`, as Cranelift writes no shorter ones. A byte of another
/// instruction that looks like a jump makes the number wrong by one, and nothing worse: the
/// number only chooses a place.
pub(super) fn slow_jumps(code: &[u8], part: Range<usize>, lead: usize) -> usize {
    let line = LINE;
    let mut slow = 0;
    for at in part {
        let Some((length, _)) = jump_at(code, at) else {
            continue;
        };
        let first = lead + fused(code, at);
        let last = lead + at + length;
        if first / line != (last - 1) / line || last.is_multiple_of(line) {
            slow += 1;
        }
    }
    slow
}

/// Where the instruction that a conditional jump at `at` is joined with starts: a `cmp`, `test`,
/// `add`, `sub`, or `and` of two registers (opcode and one byte for the registers, with or without
/// a byte for the width before them) or with a number of one byte. Where the jump is joined with
/// nothing, or with an instruction that is not known, it is the jump itself.
fn fused(code: &[u8], at: usize) -> usize {
    let byte = |back: usize| {
        at.checked_sub(back)
            .and_then(|place| code.get(place))
            .copied()
    };
    let is_register_form = |opcode: u8| matches!(opcode, 0x84 | 0x85 | 0x38..=0x3b | 0x28..=0x2b | 0x20..=0x23 | 0x00..=0x03);
    let width = |back: usize| usize::from(matches!(byte(back), Some(0x40..=0x4f)));
    if code.get(at) != Some(&0x0f) {
        return at;
    }
    if byte(2).is_some_and(is_register_form) {
        return at - 2 - width(3);
    }
    if byte(3) == Some(0x83) {
        return at - 3 - width(4);
    }
    at
}

/// The blocks of the innermost loop of a function, by where they start: those on a cycle through
/// the shortest jump from a later block to an earlier one that is part of a cycle. A jump back
/// from a block that Cranelift moved to the end of the function, as the one that panics, is not,
/// and a block that goes to itself is how Cranelift lists a block that does not return.
pub(super) fn innermost_loop(edges: &[(usize, usize)]) -> Option<Vec<usize>> {
    let is_back = |(from, to): &&(usize, usize)| to < from;
    // Most functions have no loop, and finding the cycles takes much longer than this.
    edges.iter().find(is_back)?;
    let mut next = Neighbors::new();
    let mut before = Neighbors::new();
    for (from, to) in edges {
        next.entry(*from).or_default().push(*to);
        before.entry(*to).or_default().push(*from);
    }
    let cycles = cycles(&next, &before);
    let (from, to) = edges
        .iter()
        .filter(is_back)
        .filter(|(from, to)| cycles.get(from) == cycles.get(to))
        .min_by_key(|(from, to)| (from - to, *to))?;
    // The blocks of the loop reach the jump back without going through its header again.
    let inside = reachable(&before, *from, Some(*to));
    Some(
        reachable(&next, *to, None)
            .intersection(&inside)
            .copied()
            .collect(),
    )
}

/// The blocks that go to each block, or that each block goes to.
type Neighbors = BTreeMap<usize, Vec<usize>>;

/// For each block, a number that it shares with the blocks that it can reach and that can reach it.
/// It goes along each edge once in each direction (the algorithm of Kosaraju): a function that makes
/// a long text has thousands of jumps back to blocks at its end.
fn cycles(next: &Neighbors, before: &Neighbors) -> BTreeMap<usize, usize> {
    let mut finished = Vec::new();
    let mut seen = BTreeSet::new();
    for start in next.keys() {
        // A block is there once more, to be finished after all that it goes to.
        let mut open = vec![(*start, false)];
        while let Some((block, is_done)) = open.pop() {
            if is_done {
                finished.push(block);
            } else if seen.insert(block) {
                open.push((block, true));
                let after = next.get(&block).into_iter().flatten();
                open.extend(after.map(|after| (*after, false)));
            }
        }
    }
    let mut cycles = BTreeMap::new();
    for start in finished.into_iter().rev() {
        let mut open = vec![start];
        while let Some(block) = open.pop() {
            if cycles.contains_key(&block) {
                continue;
            }
            cycles.insert(block, start);
            open.extend(before.get(&block).into_iter().flatten());
        }
    }
    cycles
}

/// The blocks that can be reached from `start` by the edges, and `start`, without going on from
/// `stop`.
fn reachable(next: &Neighbors, start: usize, stop: Option<usize>) -> BTreeSet<usize> {
    let mut seen = BTreeSet::from([start]);
    let mut open = vec![start];
    while let Some(block) = open.pop() {
        if stop == Some(block) {
            continue;
        }
        for after in next.get(&block).into_iter().flatten() {
            if seen.insert(*after) {
                open.push(*after);
            }
        }
    }
    seen
}

/// `count` bytes of instructions that do nothing, at most nine bytes each.
pub(super) fn no_operations(count: u32) -> Vec<u8> {
    const NOPS: [&[u8]; 9] = [
        &[0x90],
        &[0x66, 0x90],
        &[0x0f, 0x1f, 0x00],
        &[0x0f, 0x1f, 0x40, 0x00],
        &[0x0f, 0x1f, 0x44, 0x00, 0x00],
        &[0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00],
        &[0x0f, 0x1f, 0x80, 0x00, 0x00, 0x00, 0x00],
        &[0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0x66, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];
    let mut bytes = Vec::new();
    let mut left = usize::try_from(count).unwrap_or_default();
    while left > 0 {
        let length = left.min(NOPS.len());
        bytes.extend(NOPS.get(length - 1).copied().unwrap_or_default());
        left -= length;
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::{innermost_loop, no_operations, slow_jumps};

    // [TST-17]
    #[test]
    fn the_innermost_loop_is_the_blocks_on_the_shortest_cycle_back() {
        // 0 -> 10 -> 20 -> 30 -> 20 and 30 -> 10: the jump from 30 to 20 is the inner loop.
        let edges = [(0, 10), (10, 20), (20, 30), (30, 20), (30, 10), (30, 40)];
        assert_eq!(innermost_loop(&edges), Some(vec![20, 30]));
    }

    // [TST-17]
    #[test]
    fn a_jump_back_from_a_block_at_the_end_is_not_a_loop() {
        // 0 -> 10 -> 20, and the block at 90 that was moved to the end goes to 10, but nothing
        // that comes from 10 reaches it. A block that goes to itself is no loop either.
        let edges = [(0, 10), (10, 20), (50, 50), (90, 10)];
        assert_eq!(innermost_loop(&edges), None);
    }

    // [TST-17], [ARC-20]
    #[test]
    fn the_innermost_loop_is_found_among_thousands_of_jumps_back() {
        // Each block of a long line goes to one far behind it, which goes back to the next one, and
        // only the last blocks are a loop.
        let count = 20_000;
        let mut edges = Vec::new();
        for block in 0..count {
            edges.push((block, block + 1));
            edges.push((block, count * 3 - block));
            edges.push((count * 3 - block, block + 1));
        }
        edges.push((count, count - 2));
        let found = innermost_loop(&edges).unwrap();
        assert_eq!(found.first(), Some(&(count - 2)));
        assert!(found.contains(&count) && !found.contains(&(count - 3)));
    }

    // [TST-17]
    #[test]
    fn a_jump_that_crosses_a_line_of_32_bytes_is_slow() {
        // A jump of 6 bytes, with the 2 bytes of its `test` before it, from the byte 4.
        let mut code = vec![0x90; 2];
        code.extend([0x84, 0xc9, 0x0f, 0x85, 0, 0, 0, 0]);
        assert_eq!(slow_jumps(&code, 0..10, 0), 0);
        // The jump alone ends at the byte 32 if the code starts 22 bytes in.
        assert_eq!(slow_jumps(&code, 0..10, 22), 1);
        // The `test` starts in the line before when the code starts 28 bytes in.
        assert_eq!(slow_jumps(&code, 0..10, 28), 1);
        // The part before the jump is not looked at.
        assert_eq!(slow_jumps(&code, 0..2, 28), 0);
    }

    // [TST-17]
    #[test]
    fn a_jump_of_5_bytes_is_slow_at_the_end_of_a_line_and_across_it() {
        let code = [0xe9, 0, 0, 0, 0];
        assert_eq!(slow_jumps(&code, 0..5, 26), 0);
        assert_eq!(slow_jumps(&code, 0..5, 27), 1);
        assert_eq!(slow_jumps(&code, 0..5, 28), 1);
    }

    // [TST-17]
    #[test]
    fn no_operations_have_the_length_that_is_asked_for() {
        for count in 0..64 {
            assert_eq!(no_operations(count).len(), usize::try_from(count).unwrap());
        }
    }
}
