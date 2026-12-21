//! The uses of effects, operations, traits, members, type parameters, and import aliases.

use asterion_resolve::SignatureKind;
use asterion_span::{Anchor, ItemId, Span, TextRange};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::files::File;
use crate::project::editor::rename;
use crate::project::editor::uses::{self, Collect};

fn target_item(collect: &Collect<'_>) -> Option<ItemId> {
    let file = rename::kept_file(collect.kept, collect.target.file)?;
    let token = uses::target_token(&uses::parse(file), collect.target.range)?;
    let declaration = file.declarations.iter().find(|declaration| {
        asterion_syntax::child_tokens(declaration.syntax.syntax())
            .find(|token| {
                matches!(
                    token.kind(),
                    SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
                )
            })
            .is_some_and(|name| name.text_range() == token.text_range())
    })?;
    Some(declaration.id)
}

pub(super) fn effect(collect: &mut Collect<'_>) {
    uses::add_spots(collect);
    let Some(file) = rename::kept_file(collect.kept, collect.target.file) else {
        return;
    };
    let parsed = uses::parse(file);
    let Some(token) = uses::target_token(&parsed, collect.target.range) else {
        return;
    };
    let effect_range = token.parent().map(|parent| parent.text_range());
    let old = collect.old();
    let place = Span {
        file: collect.target.file,
        range: collect.target.range,
    };
    let files: Vec<_> = collect
        .kept
        .files
        .iter()
        .map(|file| (file.id, uses::text(file)))
        .collect();
    for (id, text) in files {
        let parsed = asterion_syntax::parse(&text).syntax();
        let spots = collect.spots(id).to_vec();
        for node in parsed.descendants() {
            if node.kind() != SyntaxKind::FieldExpr {
                continue;
            }
            let Some(root) = root_name_token(&node) else {
                continue;
            };
            if root.text() != old {
                continue;
            }
            let refers = spots.iter().any(|spot| {
                if !node.text_range().contains_range(spot.range) {
                    return false;
                }
                let Some(found) = spot.referred.as_ref().and_then(|referred| referred.place) else {
                    return false;
                };
                found == place
                    || (found.file == collect.target.file
                        && effect_range.is_some_and(|range| range.contains_range(found.range)))
            });
            if refers {
                collect.add_name(id, root.text_range());
            }
        }
    }
}

pub(super) fn operation(collect: &mut Collect<'_>) {
    uses::add_spots(collect);
    let Some(file) = rename::kept_file(collect.kept, collect.target.file) else {
        return;
    };
    let parsed = uses::parse(file);
    let Some(token) = uses::target_token(&parsed, collect.target.range) else {
        return;
    };
    let Some(effect) = token.parent().and_then(|parent| {
        parent
            .parent()
            .filter(|parent| parent.kind() == SyntaxKind::Effect)
    }) else {
        return;
    };
    let Some(effect_name) = uses::ident_tokens(&effect).next() else {
        return;
    };
    let effect_place = Span {
        file: collect.target.file,
        range: effect_name.text_range(),
    };
    let old = collect.old();
    let files: Vec<_> = collect
        .kept
        .files
        .iter()
        .map(|file| (file.id, uses::text(file)))
        .collect();
    for (id, text) in files {
        let parsed = asterion_syntax::parse(&text).syntax();
        let spots = collect.spots(id).to_vec();
        for node in parsed.descendants() {
            if node.kind() != SyntaxKind::Clause {
                continue;
            }
            let Some(clause) = ast::Clause::cast(node) else {
                continue;
            };
            let Some(operation) = clause.operation() else {
                continue;
            };
            if operation.text() != old {
                continue;
            }
            let Some(effect) = clause.effect() else {
                continue;
            };
            let effect_range = effect.syntax().text_range();
            let refers = spots.iter().any(|spot| {
                spot.referred.as_ref().and_then(|referred| referred.place) == Some(effect_place)
                    && overlap(spot.range, effect_range)
            });
            if refers {
                collect.add_name(id, operation.text_range());
            }
        }
    }
}

fn overlap(left: TextRange, right: TextRange) -> bool {
    left.start() <= right.end() && right.start() <= left.end()
}

pub(super) fn trait_name(collect: &mut Collect<'_>) {
    uses::add_spots(collect);
    let Some(item) = target_item(collect) else {
        return;
    };
    let Some(file) = rename::kept_file(collect.kept, collect.target.file) else {
        return;
    };
    let parsed = uses::parse(file);
    let Some(token) = uses::target_token(&parsed, collect.target.range) else {
        return;
    };
    let trait_range = token.parent().map(|parent| parent.text_range());
    let old = collect.old();
    let places = member_places(collect, item, None);
    let files: Vec<_> = collect
        .kept
        .files
        .iter()
        .map(|file| (file.id, uses::text(file)))
        .collect();
    for (id, text) in files {
        let parsed = asterion_syntax::parse(&text).syntax();
        let spots = collect.spots(id).to_vec();
        for node in parsed.descendants() {
            if node.kind() != SyntaxKind::FieldExpr {
                continue;
            }
            let Some(root) = root_name_token(&node) else {
                continue;
            };
            if root.text() != old {
                continue;
            }
            let refers = spots.iter().any(|spot| {
                if !node.text_range().contains_range(spot.range) {
                    return false;
                }
                let Some(found) = spot.referred.as_ref().and_then(|referred| referred.place) else {
                    return false;
                };
                places.contains(&found)
                    || (found.file == collect.target.file
                        && trait_range.is_some_and(|range| range.contains_range(found.range)))
            });
            if refers {
                collect.add_name(id, root.text_range());
            }
        }
    }
    collect_trait_bounds(collect, item);
}

pub(super) fn trait_member(collect: &mut Collect<'_>) {
    uses::add_spots(collect);
    let Some(file) = rename::kept_file(collect.kept, collect.target.file) else {
        return;
    };
    let parsed = uses::parse(file);
    let Some(token) = uses::target_token(&parsed, collect.target.range) else {
        return;
    };
    let old = collect.old();
    let (trait_item, span_places) = trait_member_target(collect, file, &token, &old);
    add_member_spots(collect, &span_places, &old);
    if let Some(trait_id) = trait_item {
        collect_trait_bounds(collect, trait_id);
    }
}

fn trait_member_target(
    collect: &Collect<'_>,
    file: &File,
    token: &SyntaxToken,
    old: &str,
) -> (Option<ItemId>, Vec<Span>) {
    let mut target = None;
    let mut places = vec![Span {
        file: collect.target.file,
        range: collect.target.range,
    }];
    let member = token.parent().and_then(|parent| {
        parent
            .ancestors()
            .find(|node| matches!(node.kind(), SyntaxKind::Trait | SyntaxKind::Impl))
    });
    let Some(node) = member else {
        return (target, places);
    };
    let owner = file
        .declarations
        .iter()
        .find(|declaration| declaration.syntax.syntax().text_range() == node.text_range())
        .map(|declaration| declaration.id);
    if node.kind() == SyntaxKind::Trait {
        if let Some(id) = owner {
            target = Some(id);
            places.extend(member_decl_spans(collect, id, old));
        }
    } else if let Some(impl_id) = owner
        && let Some(signature) = collect.kept.resolution.signature(impl_id)
        && let SignatureKind::Impl(implementation) = &signature.kind
        && let Ok(of) = implementation.of
    {
        target = Some(of);
        places.extend(member_decl_spans(collect, of, old));
        for member in &implementation.members {
            if collect.kept.symbols.text(member.name) == old
                && let Some(range) = member_range(collect, member.item)
            {
                places.push(Span {
                    file: member.item.file,
                    range,
                });
            }
        }
    }
    (target, places)
}

fn add_member_spots(collect: &mut Collect<'_>, places: &[Span], old: &str) {
    let files: Vec<_> = collect
        .kept
        .files
        .iter()
        .map(|file| (file.id, uses::text(file)))
        .collect();
    for (id, text) in files {
        let parsed = asterion_syntax::parse(&text).syntax();
        let spots = collect.spots(id).to_vec();
        for spot in spots {
            let Some(place) = spot.referred.as_ref().and_then(|referred| referred.place) else {
                continue;
            };
            if places.contains(&place)
                && let Some(found) = uses::spot_token(&parsed, spot.range, old)
            {
                collect.add_name(id, found);
            }
        }
    }
}

fn member_decl_spans(collect: &Collect<'_>, trait_item: ItemId, old: &str) -> Vec<Span> {
    let mut places = Vec::new();
    let Some(file) = rename::kept_file(collect.kept, trait_item.file) else {
        return places;
    };
    let Some(declaration) = file
        .declarations
        .iter()
        .find(|declaration| declaration.id == trait_item)
    else {
        return places;
    };
    for token in uses::ident_tokens(declaration.syntax.syntax()) {
        if token.text() != old {
            continue;
        }
        let is_member_name = token
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::Fn)
            && token
                .parent()
                .and_then(|parent| parent.parent())
                .is_some_and(|parent| parent.kind() == SyntaxKind::MemberList);
        if is_member_name {
            places.push(Span {
                file: trait_item.file,
                range: token.text_range(),
            });
        }
    }
    for (item, signature) in collect.kept.resolution.signatures() {
        let SignatureKind::Impl(implementation) = &signature.kind else {
            continue;
        };
        if implementation.of != Ok(trait_item) {
            continue;
        }
        for member in &implementation.members {
            if collect.kept.symbols.text(member.name) != old {
                continue;
            }
            let _ = item;
            if let Some(range) = member_range(collect, member.item) {
                places.push(Span {
                    file: member.item.file,
                    range,
                });
            }
        }
    }
    places
}

fn member_range(collect: &Collect<'_>, item: ItemId) -> Option<TextRange> {
    let file = rename::kept_file(collect.kept, item.file)?;
    rename::declaration_range(file, item)
}

fn member_places(collect: &Collect<'_>, trait_item: ItemId, old: Option<&str>) -> Vec<Span> {
    let Some(file) = rename::kept_file(collect.kept, trait_item.file) else {
        return Vec::new();
    };
    let Some(declaration) = file
        .declarations
        .iter()
        .find(|declaration| declaration.id == trait_item)
    else {
        return Vec::new();
    };
    let filter = |token: &SyntaxToken| old.is_none_or(|old| token.text() == old);
    let places = uses::ident_tokens(declaration.syntax.syntax())
        .filter(|token| filter(token))
        .filter(|token| {
            token
                .parent()
                .and_then(|parent| parent.parent())
                .is_some_and(|parent| parent.kind() == SyntaxKind::MemberList)
        })
        .map(|token| Span {
            file: trait_item.file,
            range: token.text_range(),
        });
    places.collect()
}

fn collect_trait_bounds(collect: &mut Collect<'_>, trait_item: ItemId) {
    let entries: Vec<_> = collect
        .kept
        .resolution
        .signatures()
        .map(|(item, signature)| (item, signature.clone()))
        .collect();
    for (item, signature) in entries {
        let file_id = item.file;
        let Some(file) = rename::kept_file(collect.kept, file_id) else {
            continue;
        };
        let mut nodes = Vec::new();
        if let SignatureKind::Impl(implementation) = &signature.kind
            && implementation.of == Ok(trait_item)
        {
            nodes.push(implementation.node);
        }
        for generic in &signature.generics {
            for bound in &generic.bounds {
                if bound.of == Ok(trait_item) {
                    nodes.push(bound.node);
                }
            }
        }
        if let SignatureKind::Trait(trait_signature) = &signature.kind {
            for bound in &trait_signature.required {
                if bound.of == Ok(trait_item) {
                    nodes.push(bound.node);
                }
            }
        }
        for node in nodes {
            let Some(range) = file.map.find(Anchor { item, node }) else {
                continue;
            };
            if range.is_empty() {
                continue;
            }
            let parsed = uses::parse(file);
            for token in uses::ident_tokens(&parsed) {
                if range.contains_range(token.text_range()) && token.text() == collect.target.name {
                    collect.add_name(file_id, token.text_range());
                }
            }
        }
    }
}

fn root_name_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    let field = ast::FieldExpr::cast(node.clone())?;
    match field.value()? {
        ast::Expr::NameExpr(name) => uses::ident_tokens(name.syntax()).find(|token| {
            matches!(
                token.kind(),
                SyntaxKind::UpperIdent | SyntaxKind::LowerIdent
            )
        }),
        ast::Expr::FieldExpr(inner) => root_name_token(inner.syntax()),
        ast::Expr::ParenExpr(inner) => root_name_token(inner.inner()?.syntax()),
        ast::Expr::Literal(_)
        | ast::Expr::StringLit(_)
        | ast::Expr::TemplateExpr(_)
        | ast::Expr::HoleExpr(_)
        | ast::Expr::TupleExpr(_)
        | ast::Expr::ArrayExpr(_)
        | ast::Expr::RecordExpr(_)
        | ast::Expr::UpdateExpr(_)
        | ast::Expr::Block(_)
        | ast::Expr::IfExpr(_)
        | ast::Expr::MatchExpr(_)
        | ast::Expr::HandleExpr(_)
        | ast::Expr::ForExpr(_)
        | ast::Expr::WhileExpr(_)
        | ast::Expr::ClosureExpr(_)
        | ast::Expr::ReturnExpr(_)
        | ast::Expr::BreakExpr(_)
        | ast::Expr::ContinueExpr(_)
        | ast::Expr::PipeExpr(_)
        | ast::Expr::BinaryExpr(_)
        | ast::Expr::UnaryExpr(_)
        | ast::Expr::CallExpr(_)
        | ast::Expr::IndexExpr(_)
        | ast::Expr::QuestionExpr(_)
        | ast::Expr::TryExpr(_) => None,
    }
}
