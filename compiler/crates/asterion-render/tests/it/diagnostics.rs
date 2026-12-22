//! How diagnostics look in a terminal and as JSON.

use asterion_diag::{Diagnostic, Diagnostics, Edit, Hint, Location, Report};
use asterion_render::{Color, Sources};
use asterion_span::{Anchor, ItemId, NodeId, SourceFiles, Span, SymbolTable, TextRange, TextSize};
use asterion_spec::SpecRule;

const CODE: &str = "fn main() {\n  let å = read()\n\tsend(å)\n\n\n  send(å)\n}\n";

/// The `number`-th place where `text` appears in `CODE`.
fn find(files: &mut SourceFiles, text: &str, number: usize) -> Location {
    let (start, found) = CODE.match_indices(text).nth(number).unwrap();
    Location::Text(Span {
        file: files.add("src/main.ast", CODE),
        range: TextRange::at(u32::try_from(start).unwrap().into(), TextSize::of(found)),
    })
}

fn used_twice(files: &mut SourceFiles) -> Diagnostic {
    let first = find(files, "å", 1);
    let Location::Text(Span { file, .. }) = first else {
        panic!("`find` returns text")
    };
    let again = match find(files, "å", 2) {
        Location::Text(span) => Location::Text(Span { file, ..span }),
        node @ Location::Node(_) => node,
    };
    let mut diagnostics = Diagnostics::default();
    diagnostics.error(
        Report::new(SpecRule::MODE_41, again, "`å` was already used")
            .label(first, "used up here")
            .note("`å` is unique, so it has one owner at a time")
            .hint(Hint {
                message: "copy it for the first call".to_owned(),
                edits: vec![Edit::Replace {
                    location: first,
                    replacement: "copy(å)".to_owned(),
                }],
            }),
    );
    diagnostics.iter().next().unwrap().clone()
}

fn terminal(diagnostic: &Diagnostic, sources: &Sources<'_>, color: Color) -> String {
    let mut out = String::new();
    asterion_render::to_terminal(&mut out, diagnostic, sources, color).unwrap();
    out
}

// [ARC-22]
#[test]
fn terminal_shows_the_problem_the_place_and_a_fix() {
    let mut files = SourceFiles::default();
    let diagnostic = used_twice(&mut files);
    let sources = Sources {
        files: &files,
        find_node: &|_| None,
    };
    insta::assert_snapshot!(terminal(&diagnostic, &sources, Color::Plain));
}

// [ARC-22]
#[test]
fn a_label_at_the_place_of_the_problem_stands_beside_its_mark() {
    let mut files = SourceFiles::default();
    let place = find(&mut files, "read()", 0);
    let mut diagnostics = Diagnostics::default();
    let report = Report::new(SpecRule::EFF_06, place, "`main` can fail");
    diagnostics.error(report.label(place, "here"));
    let sources = Sources {
        files: &files,
        find_node: &|_| None,
    };
    let shown = terminal(diagnostics.iter().next().unwrap(), &sources, Color::Plain);
    assert!(shown.contains("^^^^^^ here\n"), "{shown}");
    assert!(!shown.contains("----"), "{shown}");
}

#[test]
fn colors_change_nothing_but_colors() {
    let mut files = SourceFiles::default();
    let diagnostic = used_twice(&mut files);
    let sources = Sources {
        files: &files,
        find_node: &|_| None,
    };
    let mut colored = terminal(&diagnostic, &sources, Color::Ansi);
    for code in ["\u{1b}[1;31m", "\u{1b}[1;34m", "\u{1b}[0m"] {
        assert!(colored.contains(code));
        colored = colored.replace(code, "");
    }
    assert_eq!(colored, terminal(&diagnostic, &sources, Color::Plain));
}

#[test]
fn json_has_resolved_positions() {
    let mut files = SourceFiles::default();
    let diagnostic = used_twice(&mut files);
    let sources = Sources {
        files: &files,
        find_node: &|_| None,
    };
    let json =
        serde_json::to_string_pretty(&asterion_render::to_json(&diagnostic, &sources)).unwrap();
    insta::assert_snapshot!(json);
}

#[test]
fn nodes_are_looked_up_when_shown() {
    let mut files = SourceFiles::default();
    let Location::Text(span) = find(&mut files, "read", 0) else {
        panic!("`find` returns text")
    };
    let anchor = Anchor {
        item: ItemId {
            file: span.file,
            name: SymbolTable::default().intern("main"),
            earlier_duplicates: 0,
        },
        node: NodeId::ROOT,
    };
    let mut diagnostics = Diagnostics::default();
    diagnostics.warning(Report::new(
        SpecRule::EXP_45,
        Location::Node(anchor),
        "unused",
    ));
    let shown = |find_node: &dyn Fn(Anchor) -> Option<Span>| {
        let sources = Sources {
            files: &files,
            find_node,
        };
        terminal(diagnostics.iter().next().unwrap(), &sources, Color::Plain)
    };
    assert!(shown(&|_| Some(span)).contains("src/main.ast:2:11"));
    assert!(
        !shown(&|_| None).contains("src/main.ast"),
        "the node is gone"
    );
}
