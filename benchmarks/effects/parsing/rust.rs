/// Rows of dollar signs that get longer, each with a line end after it.
struct Input {
    rows: i64,
    row: i64,
    left: i64,
}

impl Iterator for Input {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        if self.row > self.rows {
            return None;
        }
        if self.left == 0 {
            self.row += 1;
            self.left = self.row;
            return Some('\n');
        }
        self.left -= 1;
        Some('$')
    }
}

fn parse(input: &mut dyn Iterator<Item = char>, found: &mut dyn FnMut(i64)) {
    let mut count = 0;
    for next in input {
        match next {
            '$' => count += 1,
            '\n' => {
                found(count);
                count = 0;
            }
            _ => return,
        }
    }
}

fn main() {
    let rows = rounds::size() as i64;
    rounds::run(|| {
        let mut sum = 0;
        parse(
            &mut Input {
                rows,
                row: 0,
                left: 0,
            },
            &mut |count| sum += count,
        );
        sum.to_string()
    });
}
