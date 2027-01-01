//! Where the text of an edit goes: arms, fields, effects, and other names. A message says what is
//! missing; how that is written into this file is found out here.

use asterion_compile::asterion_syntax::ast::{self, AstNode};
use asterion_compile::asterion_syntax::{self, Answers, SyntaxKind, SyntaxNode, SyntaxToken};
use asterion_diag::{Edge, Edit};
use asterion_span::{TextRange, TextSize};

use crate::hints::reported::Change;

/// The file that is changed.
#[derive(Clone, Copy)]
pub(super) struct Layout<'source> {
    pub(super) source: &'source str,
    pub(super) root: &'source SyntaxNode,
}

impl<'source> Layout<'source> {
    /// The changes that an edit of the code at `range` stands for. `None` if the code there is not
    /// what the edit is about.
    pub(super) fn changes(self, edit: &Edit, range: TextRange) -> Option<Vec<Change>> {
        let change = match edit {
            Edit::Replace { replacement, .. } => Change {
                range,
                text: replacement.clone(),
            },
            Edit::Insert { side, text, .. } => insert(range, *side, text),
            Edit::Follow { text, .. } => return self.follow(range, text),
            Edit::Answer { can_fail, .. } => {
                let answers = if *can_fail {
                    Answers::Results
                } else {
                    Answers::Values
                };
                return self.answer(range, answers);
            }
            Edit::Rename { from, to, .. } => {
                self.rename(range, from, to, &format!("{from}: {to}"))?
            }
            Edit::RenameField { from, to, .. } => {
                self.rename(range, from, to, &format!("{to}: {from}"))?
            }
            Edit::Effects { effects, .. } => self.effects(range, effects)?,
            Edit::Arms { arms, .. } => self.arms(range, arms)?,
            Edit::Derive { name, .. } => self.derive(range, name)?,
            Edit::Bounds { names, .. } => self.bounds(range, names)?,
            Edit::Fields { fields, .. } => self.fields(range, fields)?,
            // `Imports` does these.
            Edit::Import { .. } | Edit::DropImported(_) => return None,
        };
        Some(vec![change])
    }

    /// Writes something after the value at `range`, which gets parentheses if the dot would belong
    /// only to its last part.
    fn follow(self, range: TextRange, text: &str) -> Option<Vec<Change>> {
        let node = self.exactly(range)?;
        let is_one = matches!(
            node.kind(),
            SyntaxKind::NameExpr
                | SyntaxKind::Literal
                | SyntaxKind::StringLit
                | SyntaxKind::ParenExpr
                | SyntaxKind::TupleExpr
                | SyntaxKind::ArrayExpr
                | SyntaxKind::FieldExpr
                | SyntaxKind::CallExpr
                | SyntaxKind::IndexExpr
                | SyntaxKind::QuestionExpr
        );
        let mut changes = Vec::new();
        if !is_one {
            changes.push(insert(range, Edge::Before, "("));
        }
        let end = if is_one { "" } else { ")" };
        changes.push(insert(range, Edge::After, &format!("{end}{text}")));
        Some(changes)
    }

    /// Writes the call of `resume` at `range` as the answer alone.
    fn answer(self, range: TextRange, answers: Answers) -> Option<Vec<Change>> {
        let call = ast::CallExpr::cast(self.exactly(range)?)?;
        let changes = asterion_syntax::without_resume(&call, answers)?;
        let changes = changes.into_iter().map(|new| Change {
            range: new.range,
            text: new.text,
        });
        Some(changes.collect())
    }

    /// Adds a trait to the `deriving` of the type whose name is at `range`.
    fn derive(self, range: TextRange, name: &str) -> Option<Change> {
        let declared = self
            .covering(range)?
            .ancestors()
            .find_map(ast::TypeDecl::cast)?;
        let Some(clause) = declared.deriving() else {
            let end = end_of(declared.syntax());
            return Some(inserted(end, format!(" deriving ({name})")));
        };
        let last = clause.traits().last()?;
        Some(inserted(end_of(last.syntax()), format!(", {name}")))
    }

    /// Adds traits to the bounds of the type parameter whose name is at `range`.
    fn bounds(self, range: TextRange, names: &[String]) -> Option<Change> {
        let node = self.covering(range)?;
        let parameter = node.ancestors().find_map(ast::GenericParam::cast)?;
        let start = match parameter.bounds().last() {
            Some(_) => " +",
            None => ":",
        };
        let end = end_of(parameter.syntax());
        Some(inserted(end, format!("{start} {}", names.join(" + "))))
    }

    /// The largest expression whose code is exactly at `range`.
    fn exactly(self, range: TextRange) -> Option<SyntaxNode> {
        let around = self.covering(range)?;
        let around = around.ancestors();
        let same = around.filter(|node| {
            code_range(node) == Some(range) && ast::Expr::cast(node.clone()).is_some()
        });
        same.last()
    }

    /// Gives the last name `from` in `range` the name `to`. Where it is a field and its value at once, as in
    /// `Point { x }`, only one of the two gets it, and `both` is what stands there then.
    fn rename(self, range: TextRange, from: &str, to: &str, both: &str) -> Option<Change> {
        let name = tokens(&self.covering(range)?)
            .filter(|token| range.contains_range(token.text_range()) && token.text() == from)
            .last()?;
        let parent = name.parent()?;
        let is_short = ast::RecordPatField::cast(parent.clone())
            .is_some_and(|field| field.pattern().is_none())
            || ast::RecordExprField::cast(parent).is_some_and(|field| field.value().is_none());
        let text = if is_short { both } else { to };
        Some(Change {
            range: name.text_range(),
            text: text.to_owned(),
        })
    }

    /// Adds effects to what the function or closure around `range` says.
    fn effects(self, range: TextRange, effects: &[String]) -> Option<Change> {
        let node = self.covering(range)?;
        let mut around = node.ancestors();
        let (row, result, parameters) = around.find_map(|node| {
            if let Some(function) = ast::Fn::cast(node.clone()) {
                let parameters = function.params()?.syntax().clone();
                return Some((function.effects(), function.return_type(), parameters));
            }
            let closure = ast::ClosureExpr::cast(node)?;
            let parameters = closure.params()?.syntax().clone();
            Some((closure.effects(), closure.return_type(), parameters))
        })?;
        let effects = effects.join(", ");
        if let Some(row) = row {
            // The parameter that stands for all other effects stays the last one (EFF-08).
            let rest = row
                .effects()
                .last()
                .filter(|last| self.is_parameter(last.syntax()));
            if let Some(rest) = rest {
                let start = code_range(rest.syntax())?.start();
                return Some(inserted(start, format!("{effects}, ")));
            }
            let last = row.effects().last().map(|effect| end_of(effect.syntax()));
            return Some(match last {
                Some(end) => inserted(end, format!(", {effects}")),
                // `does ()`
                None => Change {
                    range: code_range(row.syntax())?,
                    text: effects,
                },
            });
        }
        let end = result.map_or_else(|| end_of(&parameters), |result| end_of(result.syntax()));
        Some(inserted(end, format!(" does {effects}")))
    }

    /// Whether the code of `node` is the name of a type parameter of a declaration around it.
    fn is_parameter(self, node: &SyntaxNode) -> bool {
        let Some(range) = code_range(node) else {
            return false;
        };
        let name = self.text(range);
        let lists = node
            .ancestors()
            .flat_map(|around| around.children().filter_map(ast::GenericParams::cast));
        let names = lists
            .flat_map(|list| list.params())
            .filter_map(|one| one.name());
        names.into_iter().any(|one| one.text() == name)
    }

    /// Adds arms to the `match` at `range`, or clauses to the `handle`, each on its own line.
    fn arms(self, range: TextRange, arms: &[String]) -> Option<Change> {
        let node = self.at(range, &[SyntaxKind::MatchExpr, SyntaxKind::HandleExpr])?;
        let list = node.children().find(|child| {
            matches!(
                child.kind(),
                SyntaxKind::MatchArmList | SyntaxKind::ClauseList
            )
        })?;
        let mut own = tokens(&list);
        let open = own.find(|token| token.kind() == SyntaxKind::LBrace)?;
        let close = own
            .last()
            .filter(|token| token.kind() == SyntaxKind::RBrace)?;
        let inside = TextRange::new(open.text_range().end(), close.text_range().start());
        let outer = self.indent(node.text_range().start());
        let new = arms.iter().map(|arm| format!("{outer}  {arm}\n"));
        let new: String = new.collect();
        let text = self.text(inside);
        if text.contains('\n') {
            // They go before the line of the closing brace.
            let kept = text.trim_end_matches([' ', '\n']);
            let at = inside.start() + size(kept.len());
            let range = TextRange::new(at, close.text_range().start());
            return Some(Change {
                range,
                text: format!("\n{new}{outer}"),
            });
        }
        let present = list.children().map(|arm| {
            let arm = code_range(&arm).map(|range| self.text(range));
            format!("{outer}  {}\n", arm.unwrap_or_default())
        });
        let present: String = present.collect();
        Some(Change {
            range: inside,
            text: format!("\n{present}{new}{outer}"),
        })
    }

    /// Adds fields to the record at `range`.
    fn fields(self, range: TextRange, fields: &[String]) -> Option<Change> {
        let node = self.at(range, &[SyntaxKind::RecordExpr])?;
        let record = ast::RecordExpr::cast(node.clone())?;
        let record_fields = record.fields()?.syntax().clone();
        let mut own: Vec<_> = tokens(&record_fields)
            .filter(|token| !token.kind().is_trivia())
            .collect();
        let close = own
            .pop()
            .filter(|token| token.kind() == SyntaxKind::RBrace)?;
        let last = own.pop()?;
        let between = self.text(TextRange::new(
            last.text_range().end(),
            close.text_range().start(),
        ));
        let is_long = between.contains('\n') && last.kind() != SyntaxKind::LBrace;
        let separator = if matches!(last.kind(), SyntaxKind::LBrace | SyntaxKind::Comma) {
            ""
        } else {
            ","
        };
        let text = if is_long {
            let indent = self.indent(last.text_range().start());
            let fields = fields.iter().map(|field| format!("\n{indent}{field},"));
            format!("{separator}{}", fields.collect::<String>())
        } else {
            let end = if between.is_empty() { " " } else { "" };
            format!("{separator} {}{end}", fields.join(", "))
        };
        Some(inserted(last.text_range().end(), text))
    }

    /// The innermost node of one of these kinds around the whole range, which starts there.
    fn at(self, range: TextRange, kinds: &[SyntaxKind]) -> Option<SyntaxNode> {
        let mut around = self.covering(range)?.ancestors();
        around.find(|node| kinds.contains(&node.kind()))
    }

    fn covering(self, range: TextRange) -> Option<SyntaxNode> {
        let whole = self.root.text_range();
        whole.contains_range(range).then(|| {
            let element = self.root.covering_element(range);
            element.as_node().cloned().or_else(|| element.parent())
        })?
    }

    fn text(self, range: TextRange) -> &'source str {
        let range = usize::from(range.start())..usize::from(range.end());
        self.source.get(range).unwrap_or_default()
    }

    /// The spaces at the start of the line of a place.
    fn indent(self, at: TextSize) -> String {
        let before = self.source.get(..usize::from(at)).unwrap_or_default();
        let line = before.rsplit('\n').next().unwrap_or_default();
        let rest = line.trim_start_matches(' ');
        " ".repeat(line.len() - rest.len())
    }
}

fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    asterion_syntax::descendant_tokens(node)
}

/// The range of a node without spaces and comments around it.
fn code_range(node: &SyntaxNode) -> Option<TextRange> {
    let mut code = tokens(node).filter(|token| !token.kind().is_trivia());
    let first = code.next()?;
    let last = code.last().unwrap_or_else(|| first.clone());
    Some(first.text_range().cover(last.text_range()))
}

fn end_of(node: &SyntaxNode) -> TextSize {
    code_range(node).map_or_else(|| node.text_range().end(), TextRange::end)
}

/// Text before or after a place.
fn insert(range: TextRange, side: Edge, text: &str) -> Change {
    let at = match side {
        Edge::Before => range.start(),
        Edge::After => range.end(),
    };
    inserted(at, text.to_owned())
}

fn inserted(at: TextSize, text: String) -> Change {
    Change {
        range: TextRange::empty(at),
        text,
    }
}

fn size(length: usize) -> TextSize {
    TextSize::try_from(length).unwrap_or_default()
}
