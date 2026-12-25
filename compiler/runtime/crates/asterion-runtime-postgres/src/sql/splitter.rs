//! The statements of a file. The server refuses `create index concurrently` when another statement
//! comes with it, so each is sent alone.

use super::lexer::{self, Piece};

/// The statements of a migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Script<'text> {
    /// Each without the `;` after it.
    pub(crate) statements: Vec<&'text str>,
    /// The first line is not `-- no transaction`.
    pub(crate) is_transaction: bool,
    /// A statement that would end the transaction of the migration, such as `commit`.
    pub(crate) breaks: Option<&'text str>,
}

/// Where the splitter is in a statement.
#[derive(Default)]
struct Statement<'text> {
    /// Its first words, as many as are needed.
    first: Vec<&'text str>,
    /// How many `(` are open.
    round: usize,
    /// How many `begin atomic` and `case` are open in the body of a function.
    blocks: usize,
    before: &'text str,
}

/// How many words say what a statement makes: `create or replace function`.
const FIRST: usize = 4;

/// Divides a file into its statements.
pub(crate) fn script(text: &str) -> Script<'_> {
    let first = text.trim_start().lines().next().unwrap_or("");
    let mut script = Script {
        statements: Vec::new(),
        is_transaction: !first.trim_end().eq_ignore_ascii_case("-- no transaction"),
        breaks: None,
    };
    let mut start = 0;
    let mut statement = Statement::default();
    for placed in lexer::pieces(text) {
        if statement.ends_with(placed.piece) {
            script.add(text.get(start..placed.start), &statement);
            start = placed.end;
            statement = Statement::default();
        }
    }
    script.add(text.get(start..), &statement);
    script
}

impl<'text> Script<'text> {
    /// Adds a statement, unless there are only spaces and comments.
    fn add(&mut self, text: Option<&'text str>, statement: &Statement<'text>) {
        let Some(&first) = statement.first.first() else {
            return;
        };
        self.statements.extend(text.map(str::trim));
        let ends = [
            "begin",
            "start",
            "commit",
            "end",
            "rollback",
            "abort",
            "savepoint",
            "release",
        ];
        let is = |place: usize, wanted: &str| {
            let word = statement.first.get(place);
            word.is_some_and(|word| word.eq_ignore_ascii_case(wanted))
        };
        // This one leaves what was done to somebody who commits it later.
        let hands_over = is(0, "prepare") && is(1, "transaction");
        if hands_over || ends.iter().any(|end| is(0, end)) {
            self.breaks.get_or_insert(first);
        }
    }
}

impl<'text> Statement<'text> {
    /// Whether this piece is the `;` after the statement.
    fn ends_with(&mut self, piece: Piece<'text>) -> bool {
        match piece {
            Piece::Word(word) => {
                self.word(word);
                self.before = word;
            }
            Piece::Symbol('(') => self.round += 1,
            Piece::Symbol(')') => self.round = self.round.saturating_sub(1),
            Piece::Symbol(';') => return self.round == 0 && self.blocks == 0,
            // One that begins with something else is wrong, and the server says so.
            Piece::Symbol(_) | Piece::Quoted if self.first.is_empty() => self.first.push(""),
            Piece::Symbol(_) | Piece::Quoted | Piece::Space => {}
        }
        false
    }

    fn word(&mut self, word: &'text str) {
        let is = |wanted: &str| word.eq_ignore_ascii_case(wanted);
        if self.first.len() < FIRST {
            self.first.push(word);
        }
        // The body of a function can have statements of its own without quotes around it.
        if self.blocks == 0 {
            let is_body = is("atomic") && self.before.eq_ignore_ascii_case("begin");
            self.blocks = usize::from(is_body && self.makes_function());
        } else if is("case") || is("begin") {
            self.blocks += 1;
        } else if is("end") {
            self.blocks -= 1;
        }
    }

    fn makes_function(&self) -> bool {
        let has = |wanted: &str| {
            self.first
                .iter()
                .any(|word| word.eq_ignore_ascii_case(wanted))
        };
        has("create") && (has("function") || has("procedure"))
    }
}

#[cfg(test)]
mod tests {
    use super::script;

    // [PRG-129]
    #[test]
    fn a_file_is_divided_where_a_statement_ends() {
        let text = "create table a (b text default ';'); -- c; d\n\n\
                    create function f() returns int language sql as $$ select 1; $$;\n\
                    create function g() returns int begin atomic\n  select 1; \
                    select case when true then 1 end; end;\n\
                    create rule r as on insert to a do (select 1; select 2);\n/* e; */ ;\n\
                    select 'it''s;', \"x;y\"";
        let found = script(text);
        let starts: Vec<&str> = found
            .statements
            .iter()
            .map(|statement| statement.get(..12).unwrap())
            .collect();
        let expected = [
            "create table",
            "-- c; d\n\ncre",
            "create funct",
            "create rule ",
            "select 'it''",
        ];
        assert_eq!(starts, expected);
        assert!(found.is_transaction);
        assert_eq!(found.breaks, None);
        assert_eq!(script(" ; -- nothing\n").statements, Vec::<&str>::new());
    }

    // [PRG-129]
    #[test]
    fn the_first_line_says_that_there_is_no_transaction() {
        let found =
            script("-- No transaction\r\ndrop index a;\ncreate index concurrently a on b (c);\n");
        assert!(!found.is_transaction);
        assert_eq!(found.statements.len(), 2);
        assert!(script("select 1; -- no transaction").is_transaction);
        assert_eq!(script("select 1; COMMIT; end").breaks, Some("COMMIT"));
        let handed = "Prepare /* a */ transaction 'a'; select 1";
        assert_eq!(script(handed).breaks, Some("Prepare"));
        assert_eq!(script("prepare a as select 1").breaks, None);
    }
}
