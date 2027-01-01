//! Chooses the arm of a `match` by its top-level tag, literal, or text.
//!
//! The arms before the first one whose top-level pattern is not a literal or a tag are the prefix. Their
//! keys are disjoint, so the prefix is a decision tree that goes directly to the matching arm. A guard or a
//! nested pattern that fails leaves the tree for the arms that follow the prefix.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::NumberType;
use asterion_core::{Arm, Definition, Integer, Literal, Number, Pattern, PatternId, Ty};
use asterion_mir::{Block, Compared, LabelId, LocalId, Statement, Value};

use crate::code::constants;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;

use super::dispatch_text::TextKey;
use super::dispatch_word::WordChoice;

/// How a subject value is told apart at the top level.
enum SubjectKind {
    /// Its bytes.
    Text,
    /// A word or whole number, compared as this says.
    Word(Compared),
    /// The tag of a sum type, whose largest valid tag is `last`.
    Tag {
        /// The tag of the last variant.
        last: u64,
    },
}

/// One top-level key of an arm.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    /// A text literal.
    Text(String),
    /// A word or whole number literal, by its bits.
    Word(u64),
    /// A variant tag.
    Tag(u64),
}

/// The keys of a prefix, in order.
enum DispatchKeys {
    /// Text keys, by their bytes.
    Text(BTreeMap<String, usize>),
    /// Word keys, by their bits.
    Word(BTreeMap<u64, usize>),
    /// Tag keys.
    Tag(BTreeMap<u64, usize>),
}

/// What a match knows of its leading literal or tag arms.
pub(crate) struct PrefixPlan {
    /// Where an arm goes when its pattern, after its top-level key, or its condition does not fit.
    pub(crate) fallback: LabelId,
    /// How many arms are in the prefix.
    pub(crate) length: usize,
    /// How the subject is told apart.
    kind: SubjectKind,
    /// The arm of each key.
    keys: DispatchKeys,
    /// Whether each prefix arm has exactly one key, so a leaf can be that arm's code.
    unique: bool,
}

/// The keys of a text decision tree.
pub(super) struct TextChoice<'targets> {
    /// The local that holds the text.
    pub(super) subject: LocalId,
    /// The block that each arm does when its key fits.
    pub(super) targets: &'targets mut [Block],
}

/// The longest chain of byte tests before a group tests its texts directly.
pub(super) const MAX_TEXT_DEPTH: usize = 32;

/// A number that fits in a word.
pub(super) fn word_of(value: usize) -> Lowered<u64> {
    u64::try_from(value).map_err(|_| Problem::Broken("a number in a decision tree"))
}

fn literal_key(literal: &Literal, kind: &SubjectKind, keys: &mut Vec<Key>) -> Lowered<bool> {
    match kind {
        SubjectKind::Text => match literal {
            Literal::String(text) => {
                keys.push(Key::Text(text.clone()));
                Ok(true)
            }
            Literal::Integer(..)
            | Literal::Float(..)
            | Literal::Char(_)
            | Literal::Bool(_)
            | Literal::Unit => Ok(false),
        },
        SubjectKind::Word(_) => match literal {
            Literal::Integer(..) | Literal::Char(_) | Literal::Bool(_) => {
                let (_, bits) = constants::literal_bits(literal)?;
                keys.push(Key::Word(bits));
                Ok(true)
            }
            Literal::Float(..) | Literal::String(_) | Literal::Unit => Ok(false),
        },
        SubjectKind::Tag { .. } => Ok(false),
    }
}

/// Whether a comparison orders signed whole numbers.
fn is_signed(compared: Compared) -> bool {
    matches!(
        compared,
        Compared::Number(NumberType::I8 | NumberType::I16 | NumberType::I32 | NumberType::I64)
    )
}

/// Puts word keys into the order in which their comparison orders them.
fn sort_word_keys(compared: Compared, keys: &mut [(u64, usize)]) {
    if is_signed(compared) {
        keys.sort_by_key(|&(bits, _)| i64::from_be_bytes(bits.to_be_bytes()));
    } else {
        keys.sort_by_key(|&(bits, _)| bits);
    }
}

impl Lowering<'_, '_> {
    /// Finds the leading arms whose top-level keys are disjoint, and how to tell their keys apart.
    pub(crate) fn plan_prefix(&mut self, arms: &[Arm], ty: &Ty) -> Lowered<Option<PrefixPlan>> {
        let Some(kind) = self.subject_kind(ty)? else {
            return Ok(None);
        };
        let mut seen = BTreeSet::new();
        let mut entries = Vec::new();
        let mut length = 0usize;
        for arm in arms {
            let Some(mut keys) = self.pattern_keys(arm.pattern, ty, &kind)? else {
                break;
            };
            keys.sort();
            keys.dedup();
            let repeated = keys.iter().any(|key| seen.contains(key));
            if keys.is_empty() || repeated {
                break;
            }
            for key in &keys {
                seen.insert(key.clone());
            }
            for key in keys {
                entries.push((key, length));
            }
            length = length.saturating_add(1);
        }
        if length < 2 {
            return Ok(None);
        }
        let targets: BTreeSet<usize> = entries.iter().map(|(_, arm)| *arm).collect();
        let unique = entries.len() == length && targets.len() == length;
        let keys = DispatchKeys::of(&kind, entries)?;
        let fallback = self.label();
        Ok(Some(PrefixPlan {
            fallback,
            length,
            kind,
            keys,
            unique,
        }))
    }

    /// How the subject's top-level patterns are told apart, or none if this kind has no key.
    fn subject_kind(&self, ty: &Ty) -> Lowered<Option<SubjectKind>> {
        match (ty, types::number_of(ty)) {
            (_, Some(Number::Float(_))) => Ok(None),
            (_, Some(number)) => Ok(Some(SubjectKind::Word(Compared::Number(
                types::number_type(number),
            )))),
            (Ty::String, _) => Ok(Some(SubjectKind::Text)),
            (Ty::Bool | Ty::Char, _) => Ok(Some(SubjectKind::Word(Compared::Word))),
            _ if self.immediate_option(ty)?.is_some() => Ok(None),
            (Ty::Named { id, .. }, _) => {
                let declaration = self.context.declaration(*id)?;
                let Definition::Sum(variants) = &declaration.definition else {
                    return Ok(None);
                };
                let last = variants.len().saturating_sub(1);
                Ok(u64::try_from(last)
                    .ok()
                    .map(|last| SubjectKind::Tag { last }))
            }
            _ => Ok(None),
        }
    }

    /// The keys with which a pattern tells the subject apart, or none if its top level is not a key.
    fn pattern_keys(
        &self,
        pattern: PatternId,
        ty: &Ty,
        kind: &SubjectKind,
    ) -> Lowered<Option<Vec<Key>>> {
        let mut keys = Vec::new();
        if self.collect_keys(pattern, ty, kind, &mut keys)? {
            Ok(Some(keys))
        } else {
            Ok(None)
        }
    }

    fn collect_keys(
        &self,
        pattern: PatternId,
        ty: &Ty,
        kind: &SubjectKind,
        keys: &mut Vec<Key>,
    ) -> Lowered<bool> {
        let body = self.body;
        match &body.patterns[pattern] {
            Pattern::Variable(_, Some(inner)) => self.collect_keys(*inner, ty, kind, keys),
            Pattern::Literal(literal) => literal_key(literal, kind, keys),
            Pattern::Fields {
                variant: Some(variant),
                ..
            } => {
                if !matches!(kind, SubjectKind::Tag { .. }) {
                    return Ok(false);
                }
                let layout = self.context.fields_of(ty, Some(variant.as_str()))?;
                keys.push(Key::Tag(u64::from(layout.tag)));
                Ok(true)
            }
            Pattern::Or(parts) => {
                for part in parts {
                    if !self.collect_keys(*part, ty, kind, keys)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Pattern::Any
            | Pattern::Variable(_, None)
            | Pattern::Tuple(_)
            | Pattern::Array { .. }
            | Pattern::Fields { variant: None, .. }
            | Pattern::Wrapped(_) => Ok(false),
        }
    }

    /// Tests what is left of a prefix arm after its top-level key matched.
    pub(crate) fn test_after_dispatch(
        &mut self,
        pattern: PatternId,
        value: &Valued,
        plan: &PrefixPlan,
        fail: LabelId,
    ) -> Lowered<()> {
        if self.pure_head(pattern, &plan.kind) {
            return Ok(());
        }
        let body = self.body;
        if matches!(plan.kind, SubjectKind::Tag { .. })
            && let Pattern::Fields {
                variant: Some(variant),
                fields,
            } = &body.patterns[pattern]
        {
            return self.test_fields_after_tag(value, Some(variant), fields, Some(fail));
        }
        self.test_pattern(pattern, value, Some(fail))
    }

    /// Whether a pattern tests only the top-level key and has no values to give names.
    fn pure_head(&self, pattern: PatternId, kind: &SubjectKind) -> bool {
        let body = self.body;
        match &body.patterns[pattern] {
            Pattern::Literal(literal) => match kind {
                SubjectKind::Text => matches!(literal, Literal::String(_)),
                SubjectKind::Word(_) => {
                    matches!(
                        literal,
                        Literal::Integer(..) | Literal::Char(_) | Literal::Bool(_)
                    )
                }
                SubjectKind::Tag { .. } => false,
            },
            Pattern::Or(parts) => parts.iter().all(|part| self.pure_head(*part, kind)),
            Pattern::Fields {
                variant: Some(_),
                fields,
            } => {
                matches!(kind, SubjectKind::Tag { .. })
                    && fields
                        .iter()
                        .all(|field| matches!(body.patterns[field.pattern], Pattern::Any))
            }
            Pattern::Any
            | Pattern::Variable(..)
            | Pattern::Tuple(_)
            | Pattern::Array { .. }
            | Pattern::Fields { variant: None, .. }
            | Pattern::Wrapped(_) => false,
        }
    }

    /// Emits the decision tree and the switch that runs the arm it chose. The blocks are what each
    /// prefix arm does when its key fits.
    pub(crate) fn emit_dispatch(
        &mut self,
        plan: &PrefixPlan,
        value: &Valued,
        blocks: Vec<Block>,
    ) -> Lowered<()> {
        if plan.unique {
            let (body, ()) = self.block(|this| {
                let mut targets = blocks;
                this.emit_choice(plan, value, &mut targets)
            })?;
            self.emit(Statement::Labeled(plan.fallback, body));
            return Ok(());
        }
        let (body, ()) = self.block(|this| {
            let (chosen, cases) = this.chosen_locals(plan, blocks)?;
            let mut targets = Vec::new();
            let index = Ty::Integer(Integer::U32);
            for position in 0..plan.length {
                let number = this.number(index.clone(), word_of(position)?)?;
                targets.push(Block(vec![Statement::Set(chosen, number.local()?)]));
            }
            this.emit_choice(plan, value, &mut targets)?;
            let mut cases = cases;
            cases.push(Block::default());
            this.emit(Statement::Switch {
                value: chosen,
                cases,
            });
            Ok(())
        })?;
        self.emit(Statement::Labeled(plan.fallback, body));
        Ok(())
    }

    /// The local that records the arm that the tree chose, and the switch cases that run the arms.
    fn chosen_locals(
        &mut self,
        plan: &PrefixPlan,
        blocks: Vec<Block>,
    ) -> Lowered<(LocalId, Vec<Block>)> {
        let index = Ty::Integer(Integer::U32);
        let fallback = word_of(plan.length)?;
        let chosen = self.assign("chosen", index, Value::Number(fallback))?;
        Ok((chosen.local()?, blocks))
    }

    /// Emits the decision tree for the keys of the prefix.
    fn emit_choice(
        &mut self,
        plan: &PrefixPlan,
        value: &Valued,
        targets: &mut [Block],
    ) -> Lowered<()> {
        let subject = value.local()?;
        match (&plan.kind, &plan.keys) {
            (SubjectKind::Text, DispatchKeys::Text(keys)) => {
                let all: Vec<TextKey<'_>> = keys
                    .iter()
                    .map(|(text, arm)| TextKey {
                        text: text.as_str(),
                        arm: *arm,
                    })
                    .collect();
                let mut choice = TextChoice { subject, targets };
                self.emit_text_choice(&mut choice, &all)
            }
            (SubjectKind::Word(compared), DispatchKeys::Word(keys)) => {
                let mut all: Vec<(u64, usize)> =
                    keys.iter().map(|(key, arm)| (*key, *arm)).collect();
                sort_word_keys(*compared, &mut all);
                let mut choice = WordChoice {
                    subject,
                    compared: *compared,
                    constant: value.ty.clone(),
                    targets,
                    last_tag: None,
                };
                self.emit_word_tree(&mut choice, &all)
            }
            (SubjectKind::Tag { last }, DispatchKeys::Tag(keys)) => {
                let tag = self.assign("tag", Ty::Integer(Integer::U16), Value::Tag(subject))?;
                let tag_local = tag.local()?;
                let all: Vec<(u64, usize)> = keys.iter().map(|(key, arm)| (*key, *arm)).collect();
                let mut choice = WordChoice {
                    subject: tag_local,
                    compared: Compared::Word,
                    constant: Ty::Integer(Integer::U16),
                    targets,
                    last_tag: Some(*last),
                };
                self.emit_word_tree(&mut choice, &all)
            }
            _ => Err(Problem::Broken(
                "dispatch keys that do not match the subject",
            )),
        }
    }
}

impl DispatchKeys {
    /// Puts the keys into the map of their kind.
    fn of(kind: &SubjectKind, entries: Vec<(Key, usize)>) -> Lowered<Self> {
        let mut text = BTreeMap::new();
        let mut word = BTreeMap::new();
        let mut tag = BTreeMap::new();
        for (key, arm) in entries {
            match (kind, key) {
                (SubjectKind::Text, Key::Text(value)) => {
                    text.insert(value, arm);
                }
                (SubjectKind::Word(_), Key::Word(value)) => {
                    word.insert(value, arm);
                }
                (SubjectKind::Tag { .. }, Key::Tag(value)) => {
                    tag.insert(value, arm);
                }
                _ => {
                    return Err(Problem::Broken("a dispatch key of another kind"));
                }
            }
        }
        Ok(match kind {
            SubjectKind::Text => Self::Text(text),
            SubjectKind::Word(_) => Self::Word(word),
            SubjectKind::Tag { .. } => Self::Tag(tag),
        })
    }
}
