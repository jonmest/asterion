//! The parts of the runtime (PKG-23). Each part names the parts whose names it uses, so that a
//! program that gets a part also gets what it needs. The comments that the compiler leaves out are
//! never inside a text. Every name of `$` comes with the parts that a program that uses it gets.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::process::{Command, Stdio};

use asterion_js::{PartError, Parts, runtime};

/// A name or a sign of JavaScript code.
#[derive(Debug)]
struct Token {
    text: String,
    line: usize,
    /// How many brackets are open around it.
    depth: usize,
    /// Whether it comes after a `.`, as the name of a property does.
    is_property: bool,
}

/// The tokens of a text, and the lines that start inside a template.
#[derive(Debug, Default)]
struct Lexer {
    chars: Vec<char>,
    at: usize,
    line: usize,
    depth: usize,
    /// The depths at which the code inside a `${` of a template ends.
    templates: Vec<usize>,
    tokens: Vec<Token>,
    /// The token before, or a quote after a text or a number.
    previous: String,
    in_text: BTreeSet<usize>,
}

/// The words after which a `/` starts a regular expression and does not divide.
const BEFORE_EXPRESSION: [&str; 11] = [
    "return",
    "typeof",
    "case",
    "of",
    "in",
    "instanceof",
    "new",
    "throw",
    "yield",
    "await",
    "else",
];

impl Lexer {
    fn new(text: &str) -> Self {
        let mut lexer = Self {
            chars: text.chars().collect(),
            line: 1,
            ..Self::default()
        };
        while lexer.at < lexer.chars.len() {
            lexer.step();
        }
        lexer
    }

    fn peek(&self, offset: usize) -> char {
        self.chars.get(self.at + offset).copied().unwrap_or('\0')
    }

    fn step(&mut self) {
        let c = self.peek(0);
        match c {
            '\n' => {
                self.line += 1;
                self.at += 1;
            }
            ' ' | '\t' | '\r' => self.at += 1,
            '/' if self.peek(1) == '/' => {
                while self.at < self.chars.len() && self.peek(0) != '\n' {
                    self.at += 1;
                }
            }
            '/' if self.peek(1) == '*' => panic!("line {}: use `//` for comments", self.line),
            '"' | '\'' => self.string(c),
            '`' => {
                self.at += 1;
                self.template();
            }
            '/' if self.starts_expression() => self.regular_expression(),
            _ if c.is_ascii_alphabetic() || c == '_' || c == '$' => self.name(),
            _ if c.is_ascii_digit() => self.number(),
            _ => self.sign(c),
        }
    }

    fn starts_expression(&self) -> bool {
        let previous = self.previous.as_str();
        match previous.chars().next() {
            None => true,
            Some(first) if first.is_ascii_alphabetic() || first == '_' || first == '$' => {
                BEFORE_EXPRESSION.contains(&previous)
            }
            Some(_) => !matches!(previous, ")" | "]" | "}" | "\"" | "0"),
        }
    }

    fn string(&mut self, quote: char) {
        self.at += 1;
        while self.peek(0) != quote {
            assert!(
                self.peek(0) != '\n',
                "line {}: a text ends with the line",
                self.line
            );
            self.at += if self.peek(0) == '\\' { 2 } else { 1 };
        }
        self.at += 1;
        self.previous = "\"".to_owned();
    }

    /// The text of a template, up to its end or to the next `${`.
    fn template(&mut self) {
        loop {
            match self.peek(0) {
                '\\' => self.at += 2,
                '`' => {
                    self.at += 1;
                    self.previous = "\"".to_owned();
                    return;
                }
                '$' if self.peek(1) == '{' => {
                    self.templates.push(self.depth);
                    self.depth += 1;
                    self.at += 2;
                    self.previous = "{".to_owned();
                    return;
                }
                '\n' => {
                    self.line += 1;
                    self.in_text.insert(self.line);
                    self.at += 1;
                }
                '\0' => panic!("a template does not end"),
                _ => self.at += 1,
            }
        }
    }

    fn regular_expression(&mut self) {
        self.at += 1;
        let mut in_class = false;
        loop {
            match self.peek(0) {
                '\\' => self.at += 1,
                '[' => in_class = true,
                ']' => in_class = false,
                '/' if !in_class => break,
                '\n' | '\0' => panic!("line {}: a regular expression ends", self.line),
                _ => {}
            }
            self.at += 1;
        }
        self.at += 1;
        while self.peek(0).is_ascii_alphabetic() {
            self.at += 1;
        }
        self.previous = "\"".to_owned();
    }

    fn name(&mut self) {
        let start = self.at;
        while self.peek(0).is_ascii_alphanumeric() || matches!(self.peek(0), '_' | '$') {
            self.at += 1;
        }
        let text: String = self.chars[start..self.at].iter().collect();
        self.push(text, start);
    }

    fn number(&mut self) {
        while self.peek(0).is_ascii_alphanumeric() || matches!(self.peek(0), '.' | '_') {
            self.at += 1;
        }
        self.previous = "0".to_owned();
    }

    fn sign(&mut self, c: char) {
        self.at += 1;
        match c {
            '(' | '[' | '{' => {
                self.depth += 1;
                self.push(c.to_string(), self.at - 1);
            }
            '}' if self.templates.last() == Some(&(self.depth - 1)) => {
                self.templates.pop();
                self.depth -= 1;
                self.template();
            }
            ')' | ']' | '}' => {
                self.push(c.to_string(), self.at - 1);
                self.depth -= 1;
            }
            _ => self.push(c.to_string(), self.at - 1),
        }
    }

    /// Adds a token that starts at `start`.
    fn push(&mut self, text: String, start: usize) {
        let before: String = self.chars[start.saturating_sub(3)..start].iter().collect();
        let is_property = before.ends_with('.') && before != "...";
        self.previous.clone_from(&text);
        self.tokens.push(Token {
            text,
            line: self.line,
            depth: self.depth,
            is_property,
        });
    }
}

/// The depth of the code inside `const $ = (() => {`.
const TOP: usize = 2;

/// The names that the declarations at the top of the runtime declare, by the line of the name.
fn declared(tokens: &[Token]) -> Vec<(usize, &str)> {
    let mut names = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let keyword = ["const", "let", "var", "class", "function"].contains(&token.text.as_str());
        if token.depth != TOP || token.is_property || !keyword {
            continue;
        }
        let rest = tokens.iter().skip(index + 1);
        let mut rest = rest.skip_while(|next| next.text == "*").peekable();
        let Some(first) = rest.next() else { continue };
        if first.text != "{" {
            names.push((first.line, first.text.as_str()));
        }
        if ["class", "function"].contains(&token.text.as_str()) {
            continue;
        }
        // A pattern `{ a: b, c = d }`, and more names after a comma: `let a = 1, b = 2`.
        let mut before = first.text.as_str();
        while let Some(next) = rest.next() {
            if next.depth == TOP && [";", "}"].contains(&next.text.as_str()) {
                break;
            }
            let after = rest.peek().map_or("", |after| after.text.as_str());
            let in_pattern = first.text == "{" && next.depth == TOP + 1;
            let is_name = next
                .text
                .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
            let is_binding =
                in_pattern && is_name && before != "=" && [",", "}", "="].contains(&after);
            let is_more = next.depth == TOP && before == ",";
            if is_binding || is_more {
                names.push((next.line, next.text.as_str()));
            }
            before = next.text.as_str();
        }
    }
    names
}

/// Whether the token at `index` is the key of an object, as `back` in `{ front: [], back: [] }`.
fn is_key(tokens: &[Token], index: usize) -> bool {
    let before = index.checked_sub(1).and_then(|before| tokens.get(before));
    let after = tokens.get(index + 1);
    before.is_some_and(|before| before.text == "{" || before.text == ",")
        && after.is_some_and(|after| after.text == ":")
}

/// The part that gives what the tokens from `index` on name, as `system.Console`.
fn giver<'runtime>(
    parts: &Parts<'runtime>,
    tokens: &[Token],
    index: usize,
) -> Option<&'runtime str> {
    let [object, dot, name] = tokens.get(index..index + 3)? else {
        return None;
    };
    if object.is_property || dot.text != "." {
        return None;
    }
    let key = match object.text.as_str() {
        "exported" => name.text.clone(),
        _ => format!("{}.{}", object.text, name.text),
    };
    let mut giving = parts.parts.iter().filter(|part| part.gives.contains(&key));
    giving.next().map(|part| part.name)
}

/// What is wrong with the `needs` of the parts of `runtime`: for each part whose list differs from
/// the parts whose names it uses, both lists. Also each name declared twice.
fn wrong_needs(runtime: &str) -> Vec<String> {
    let parts = Parts::new(runtime).unwrap();
    let lines = runtime.lines().enumerate();
    let lines = lines.filter(|(_, line)| line.trim_start().starts_with("// part: "));
    let names = parts.parts.iter().map(|part| part.name);
    let starts: Vec<_> = lines.map(|(index, _)| index + 1).zip(names).collect();
    let part_of = |line: usize| {
        starts
            .iter()
            .rev()
            .find(|start| start.0 <= line)
            .map(|start| start.1)
    };
    let lexer = Lexer::new(runtime);
    let mut problems = Vec::new();
    let mut owners: BTreeMap<&str, &str> = BTreeMap::new();
    for (line, name) in declared(&lexer.tokens) {
        let Some(part) = part_of(line) else { continue };
        if let Some(other) = owners.insert(name, part) {
            problems.push(format!("`{name}` is declared in `{other}` and in `{part}`"));
        }
    }
    let mut used: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (index, token) in lexer.tokens.iter().enumerate() {
        let Some(part) = part_of(token.line) else {
            continue;
        };
        // A handler that another part adds, as `system.Console`.
        if let Some(giver) = giver(&parts, &lexer.tokens, index).filter(|giver| *giver != part) {
            used.entry(part).or_default().insert(giver);
        }
        let owner = owners.get(token.text.as_str());
        let is_name = !token.is_property && !is_key(&lexer.tokens, index);
        if let Some(owner) = owner.filter(|owner| **owner != part && is_name) {
            used.entry(part).or_default().insert(owner);
        }
    }
    for part in &parts.parts {
        let needs: BTreeSet<&str> = part.needs.iter().copied().collect();
        let found = used.remove(part.name).unwrap_or_default();
        if needs != found {
            problems.push(format!(
                "`{}` needs: {found:?}, but says {needs:?}",
                part.name
            ));
        }
    }
    problems
}

// [PKG-23]
#[test]
fn each_part_names_the_parts_whose_names_it_uses() {
    assert_eq!(wrong_needs(runtime()), Vec::<String>::new());
}

// [PKG-23]
#[test]
fn a_part_that_does_not_name_what_it_uses_is_found() {
    let wrong = runtime().replace(
        "// part: json needs: core, decimals",
        "// part: json needs: core",
    );
    assert_eq!(
        wrong_needs(&wrong),
        ["`json` needs: {\"core\", \"decimals\"}, but says {\"core\"}"]
    );
    let more = runtime().replace(
        "// part: json needs: core, decimals",
        "// part: json needs: core, decimals, tasks",
    );
    assert_eq!(
        wrong_needs(&more),
        ["`json` needs: {\"core\", \"decimals\"}, but says {\"core\", \"decimals\", \"tasks\"}"]
    );
    let handler = runtime().replace(
        "// part: http needs: core\n",
        "// part: http needs: core\n  const lineHandler = () => system.Console;\n",
    );
    assert_eq!(
        wrong_needs(&handler),
        ["`http` needs: {\"console\", \"core\"}, but says {\"core\"}"]
    );
    let unknown = runtime().replace(
        "// part: json needs: core, decimals",
        "// part: json needs: core, decimals, disk",
    );
    assert_eq!(
        Parts::new(&unknown),
        Err(PartError::UnknownNeed {
            part: "json".to_owned(),
            need: "disk".to_owned(),
        })
    );
}

// [PKG-23]
#[test]
fn the_comments_that_are_left_out_are_not_inside_a_text() {
    let lexer = Lexer::new(runtime());
    let lines = runtime().lines().enumerate();
    let comments = lines.filter(|(_, line)| line.trim_start().starts_with("//"));
    let inside: Vec<_> = comments
        .filter(|(index, _)| lexer.in_text.contains(&(index + 1)))
        .collect();
    assert_eq!(inside, Vec::new());
}

/// Runs a module in Node, and returns what it prints.
fn node(module: &str) -> String {
    let mut child = Command::new("node")
        .args(["--input-type=module", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(module.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

// [PRG-135]
#[test]
fn a_zone_that_the_browser_does_not_know_is_a_failure() {
    let run = "\nconst Known = Intl.DateTimeFormat;\n\
               let zone = 'Asia/Tokyo';\n\
               Intl.DateTimeFormat = function (locale, options) {\n\
                 if (options !== undefined) return new Known(locale, options);\n\
                 return { resolvedOptions: () => ({ timeZone: zone }) };\n\
               };\n\
               const shown = () => console.log(JSON.stringify($.system.Clock.zone()));\n\
               shown();\n\
               zone = 'Etc/Unknown';\n\
               shown();\n";
    let expected = "{\"tag\":\"Ok\",\"_0\":\"Asia/Tokyo\"}\n\
                    {\"tag\":\"Err\",\"_0\":{\"text\":\"Etc/Unknown\",\
                    \"form\":\"a time zone such as `Europe/Stockholm`\",\
                    \"problem\":{\"tag\":\"NotRead\"}}}\n";
    assert_eq!(node(&format!("{}{run}", runtime())), expected);
}

// [PRG-137]
#[test]
fn zones_have_the_names_of_the_database_and_their_offsets_in_far_years() {
    // January and July of the year 294246.
    let run = "\nconst names = ['US/Eastern', 'us/eastern', 'US/EASTERN', 'NZ-CHAT', 'EST5EDT', 'etc/utc',\n\
                 'ETC/UTC', 'Etc/UTC', 'europe/stockholm', 'Asia/Calcutta', 'asia/calcutta', '+01:00',\n\
                 'IST', 'PST', 'Est', 'GB-eire', 'SystemV/PST8PDT', 'America/Buenos_aires', 'US/EAstern'];\n\
               console.log(names.filter((name) => $.zone_is_known(name)).join(' '));\n\
               for (const seconds of [9223340500000n, 9223356100000n]) {\n\
                 console.log(String($.zone_offset('America/New_York', seconds)));\n\
               }\n";
    let expected = "US/Eastern NZ-CHAT EST5EDT Etc/UTC Asia/Calcutta\n-18000\n-14400\n";
    assert_eq!(node(&format!("{}{run}", runtime())), expected);
}

// [PKG-23]
#[test]
fn every_name_of_the_runtime_comes_with_the_parts_for_it() {
    let list = "\nconst names = (object) => Object.keys(object).sort();\n\
                for (const name of names($)) console.log(name);\n\
                for (const name of names($.system)) console.log(`system.${name}`);\n\
                for (const name of names($.systemWaiting)) console.log(`systemWaiting.${name}`);\n";
    let all = node(&format!("{}{list}", runtime()));
    let parts = Parts::new(runtime()).unwrap();
    let mut module = String::new();
    for name in all.lines() {
        let code = format!("$.{name}");
        let check = format!("if ({code} === undefined) console.log(\"{name}\");");
        write!(module, "{{\n{}{check}\n}}\n", parts.for_code(&code)).unwrap();
    }
    assert!(all.lines().count() > 100, "{all}");
    assert_eq!(node(&module), "");
}
