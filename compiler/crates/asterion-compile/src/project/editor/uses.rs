//! Every place that uses a name, with the text that a rename gives it.

use asterion_span::{FileId, ItemId, Span, TextRange, UnorderedSet};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::compilation::Compilation;
use crate::files::File;
use crate::project::completion::{Kept, Owner};
use crate::project::editor::rename::{self, RenameKind, RenameTarget, Seen};

pub(crate) fn occurrences(
    compilation: &Compilation,
    kept: &Kept,
    target: &RenameTarget,
    new_name: &str,
) -> Vec<Seen> {
    let mut collect = Collect {
        compilation,
        kept,
        target: target.clone(),
        new_name: new_name.to_owned(),
        seen: UnorderedSet::default(),
        edits: Vec::new(),
    };
    match target.kind {
        RenameKind::Field => field(&mut collect),
        RenameKind::Variant => add_spots(&mut collect),
        RenameKind::Effect => super::special::effect(&mut collect),
        RenameKind::Operation => super::special::operation(&mut collect),
        RenameKind::Trait => super::special::trait_name(&mut collect),
        RenameKind::TraitMember => super::special::trait_member(&mut collect),
        RenameKind::TypeParameter => super::aliases::type_parameter(&mut collect),
        RenameKind::ImportAlias => super::aliases::import_alias(&mut collect),
        RenameKind::Variable => variable(&mut collect),
        RenameKind::Function | RenameKind::Type | RenameKind::Value => {
            add_spots(&mut collect);
        }
    }
    collect.edits.sort_by(|left, right| {
        let left_path = path_of(kept, left.file);
        let right_path = path_of(kept, right.file);
        left_path
            .cmp(right_path)
            .then(left.range.start().cmp(&right.range.start()))
            .then(left.range.end().cmp(&right.range.end()))
    });
    collect.edits
}

fn path_of(kept: &Kept, file: FileId) -> &str {
    rename::kept_file(kept, file).map_or("", |found| found.shown.as_str())
}

pub(super) struct Collect<'program> {
    pub(super) compilation: &'program Compilation,
    pub(super) kept: &'program Kept,
    pub(super) target: RenameTarget,
    pub(super) new_name: String,
    seen: UnorderedSet<(FileId, usize, usize)>,
    pub(super) edits: Vec<Seen>,
}

impl Collect<'_> {
    pub(super) fn add(&mut self, file: FileId, range: TextRange, text: String) {
        let key = (file, usize::from(range.start()), usize::from(range.end()));
        if self.seen.insert(key) {
            self.edits.push(Seen { file, range, text });
        }
    }

    pub(super) fn add_name(&mut self, file: FileId, range: TextRange) {
        self.add(file, range, self.new_name.clone());
    }

    pub(super) fn add_shorthand_field(&mut self, file: FileId, range: TextRange) {
        let text = format!("{}: {}", self.new_name, self.target.name);
        self.add(file, range, text);
    }

    pub(super) fn add_shorthand_local(&mut self, file: FileId, range: TextRange) {
        let text = format!("{}: {}", self.target.name, self.new_name);
        self.add(file, range, text);
    }

    pub(super) fn spots(&self, file: FileId) -> &[crate::Spot] {
        self.compilation.index.spots(file)
    }

    pub(super) fn old(&self) -> String {
        self.target.name.clone()
    }
}

pub(super) fn text(file: &File) -> String {
    file.syntax.syntax().text().to_string()
}

pub(super) fn parse(file: &File) -> SyntaxNode {
    asterion_syntax::parse(&text(file)).syntax()
}

pub(super) fn ident_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    asterion_syntax::descendant_tokens(node).filter(|token| {
        matches!(
            token.kind(),
            SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
        )
    })
}

/// The token of `old` inside `range`, preferring the name of a method call.
pub(super) fn spot_token(parsed: &SyntaxNode, range: TextRange, old: &str) -> Option<TextRange> {
    let call = parsed
        .descendants()
        .find(|node| node.kind() == SyntaxKind::CallExpr && node.text_range() == range);
    if let Some(call) = call
        && let Some(ast::Expr::FieldExpr(field)) =
            ast::CallExpr::cast(call).and_then(|call| call.function())
        && let Some(token) = ident_tokens(field.syntax()).last()
        && token.text() == old
    {
        return Some(token.text_range());
    }
    let mut found = None;
    for token in ident_tokens(parsed) {
        if token.text() == old && range.contains_range(token.text_range()) {
            found = Some(token.text_range());
        }
    }
    found
}

pub(super) fn add_spots(collect: &mut Collect<'_>) {
    collect.add_name(collect.target.file, collect.target.range);
    let place = Span {
        file: collect.target.file,
        range: collect.target.range,
    };
    let old = collect.old();
    let files: Vec<_> = collect
        .kept
        .files
        .iter()
        .map(|file| (file.id, text(file)))
        .collect();
    for (file, text) in files {
        let parsed = asterion_syntax::parse(&text).syntax();
        let spots = collect.spots(file).to_vec();
        for spot in spots {
            if spot.referred.as_ref().and_then(|referred| referred.place) == Some(place)
                && let Some(found) = spot_token(&parsed, spot.range, &old)
            {
                collect.add_name(file, found);
            }
        }
    }
}

pub(super) fn target_token(parsed: &SyntaxNode, range: TextRange) -> Option<SyntaxToken> {
    let token = parsed.token_at_offset(range.start()).right_biased()?;
    (token.text_range() == range).then_some(token)
}

fn field(collect: &mut Collect<'_>) {
    let Some(file) = rename::kept_file(collect.kept, collect.target.file) else {
        return;
    };
    let parsed = parse(file);
    let Some(token) = target_token(&parsed, collect.target.range) else {
        return;
    };
    let Some(parent) = token.parent() else {
        return;
    };
    let Some(owner_node) = owner_node(&parent) else {
        return;
    };
    let Some(name) = ident_tokens(&owner_node).next() else {
        return;
    };
    let owner_span = Span {
        file: collect.target.file,
        range: name.text_range(),
    };
    let owner_item = owner_item(file, &owner_node);
    collect.add_name(collect.target.file, collect.target.range);
    let old = collect.old();
    let place = Span {
        file: collect.target.file,
        range: collect.target.range,
    };
    let files: Vec<_> = collect
        .kept
        .files
        .iter()
        .map(|file| (file.id, text(file)))
        .collect();
    for (id, text) in files {
        let parsed = asterion_syntax::parse(&text).syntax();
        let spots = collect.spots(id).to_vec();
        for spot in &spots {
            if spot.referred.as_ref().and_then(|referred| referred.place) == Some(place)
                && let Some(found) = spot_token(&parsed, spot.range, &old)
            {
                collect.add_name(id, found);
            }
        }
        collect_record_fields(collect, id, &parsed, &owner_span, owner_item);
    }
}

fn collect_record_fields(
    collect: &mut Collect<'_>,
    file: FileId,
    parsed: &SyntaxNode,
    owner_span: &Span,
    owner_item: Option<ItemId>,
) {
    let old = collect.old();
    for node in parsed.descendants() {
        if node.kind() == SyntaxKind::RecordExprField {
            let Some(field) = ast::RecordExprField::cast(node.clone()) else {
                continue;
            };
            if record_expr_owner(collect, file, &node, owner_span, owner_item).is_none() {
                continue;
            }
            let Some(name) = ident_tokens(&node).find(|found| found.text() == old) else {
                continue;
            };
            if field.value().is_none() {
                collect.add_shorthand_field(file, name.text_range());
            } else {
                collect.add_name(file, name.text_range());
            }
        } else if node.kind() == SyntaxKind::RecordPatField {
            if record_pat_owner(collect, file, &node, owner_span).is_none() {
                continue;
            }
            let Some(name) = ident_tokens(&node).find(|found| found.text() == old) else {
                continue;
            };
            let shorthand = node.children().next().is_none();
            if shorthand {
                collect.add_shorthand_field(file, name.text_range());
            } else {
                collect.add_name(file, name.text_range());
            }
        }
    }
}

fn record_expr_owner(
    collect: &Collect<'_>,
    file: FileId,
    node: &SyntaxNode,
    owner_span: &Span,
    owner_item: Option<ItemId>,
) -> Option<()> {
    let start = node.text_range().start();
    let spots = collect.spots(file);
    if node
        .ancestors()
        .any(|parent| parent.kind() == SyntaxKind::UpdateExpr)
    {
        let owner = owner_item?;
        let found = spots.iter().any(|spot| {
            spot.owner == Some(Owner::Named(owner)) && spot.range.contains_inclusive(start)
        });
        return found.then_some(());
    }
    let found = spots.iter().any(|spot| {
        spot.range.contains_inclusive(start)
            && spot.referred.as_ref().and_then(|referred| referred.place) == Some(*owner_span)
    });
    found.then_some(())
}

fn record_pat_owner(
    collect: &Collect<'_>,
    file: FileId,
    node: &SyntaxNode,
    owner_span: &Span,
) -> Option<()> {
    let start = node.text_range().start();
    let found = collect.spots(file).iter().any(|spot| {
        spot.range.contains_inclusive(start)
            && spot.referred.as_ref().and_then(|referred| referred.place) == Some(*owner_span)
    });
    found.then_some(())
}

fn owner_node(field: &SyntaxNode) -> Option<SyntaxNode> {
    let variant = field
        .ancestors()
        .find(|node| node.kind() == SyntaxKind::Variant);
    variant.or_else(|| {
        field
            .ancestors()
            .find(|node| node.kind() == SyntaxKind::TypeDecl)
    })
}

fn owner_item(file: &File, owner_node: &SyntaxNode) -> Option<ItemId> {
    file.declarations
        .iter()
        .find(|declaration| declaration.syntax.syntax().text_range() == owner_node.text_range())
        .map(|declaration| declaration.id)
}

fn variable(collect: &mut Collect<'_>) {
    let place = Span {
        file: collect.target.file,
        range: collect.target.range,
    };
    let old = collect.old();
    let files: Vec<_> = collect
        .kept
        .files
        .iter()
        .map(|file| (file.id, text(file)))
        .collect();
    for (file, text) in files {
        let parsed = asterion_syntax::parse(&text).syntax();
        let spots = collect.spots(file).to_vec();
        for spot in spots {
            if spot.referred.as_ref().and_then(|referred| referred.place) != Some(place) {
                continue;
            }
            let Some(found) = spot_token(&parsed, spot.range, &old) else {
                continue;
            };
            let shorthand =
                token_at(&parsed, found.start()).is_some_and(|token| shorthand_token(&token));
            if shorthand {
                collect.add_shorthand_local(file, found);
            } else {
                collect.add_name(file, found);
            }
        }
    }
    if let Some(file) = rename::kept_file(collect.kept, collect.target.file) {
        let parsed = parse(file);
        if token_at(&parsed, collect.target.range.start())
            .is_some_and(|token| shorthand_token(&token))
        {
            collect.add_shorthand_local(collect.target.file, collect.target.range);
        }
    }
}

fn token_at(parsed: &SyntaxNode, offset: asterion_span::TextSize) -> Option<SyntaxToken> {
    parsed.token_at_offset(offset).right_biased()
}

fn shorthand_token(token: &SyntaxToken) -> bool {
    let Some(parent) = token.parent() else {
        return false;
    };
    if parent.kind() == SyntaxKind::RecordExprField {
        return ast::RecordExprField::cast(parent).is_some_and(|field| field.value().is_none());
    }
    if parent.kind() == SyntaxKind::RecordPatField {
        return ast::RecordPatField::cast(parent).is_some_and(|field| field.pattern().is_none());
    }
    false
}
