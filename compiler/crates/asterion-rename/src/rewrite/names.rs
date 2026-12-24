//! The changes of names in code, each with what is before it: `std/clock` is `clock` in code, so
//! `clock.Clock.now()` changes as one.

use asterion_compile::Use;
use asterion_span::Span;
use asterion_spec::library;
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::declared::{self, Declared, What};
use crate::edits::Changes;
use crate::new_library::{self, Written};
use crate::rewrite::file::File;
use crate::rewrite::imports::Needs;
use crate::table::{Line, Target};

/// A word before a dot that stands for a module, a type, or an effect of the library.
struct Before {
    token: SyntaxToken,
    declared: Declared,
}

/// How code writes a name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// `Clock`, which is imported.
    Alone,
    /// `time.Clock`
    AfterModule,
}

/// What a name becomes.
struct Becomes {
    /// The words with dots between them.
    words: Vec<String>,
    /// The module that has to be imported, and the name that has to be imported from it.
    needs: Option<(String, Option<String>)>,
}

impl File<'_> {
    pub(super) fn change_names(&self, changes: &mut Changes, needs: &mut Needs) {
        for found in &self.uses {
            let Some(declared) = self.declared(found.place) else {
                continue;
            };
            let Some(token) = self.token(found) else {
                continue;
            };
            if is_in_import(&token) {
                continue;
            }
            // The parameters of the library's own functions change when their code is written anew.
            let is_own = found.place.file == self.id;
            if is_own && matches!(declared.what, What::Label(_) | What::Module) {
                continue;
            }
            if let What::Label(function) = &declared.what {
                self.change_label(changes, found, &declared, function);
            } else if !self.goes_on(&token, &declared) {
                self.change_name(changes, needs, found, &Before { token, declared });
            }
        }
    }

    fn token(&self, found: &Use) -> Option<SyntaxToken> {
        self.tree
            .token_at_offset(found.range.start())
            .right_biased()
    }

    /// Whether a word is only the beginning of a name, such as `Clock` in `Clock.now()`.
    fn goes_on(&self, token: &SyntaxToken, declared: &Declared) -> bool {
        if !matches!(declared.what, What::Module | What::Alone) {
            return false;
        }
        let next = declared::after(token).filter(|next| next.kind() == SyntaxKind::Dot);
        let Some(name) = next.and_then(|dot| declared::after(&dot)) else {
            return false;
        };
        let declared = self.at(&name).and_then(|place| self.declared(place));
        declared.is_some_and(|declared| declared.what != What::Module)
    }

    /// What the name at a token stands for.
    fn at(&self, token: &SyntaxToken) -> Option<Span> {
        self.places.get(&token.text_range().start()).copied()
    }

    /// The declaration of the library that a word before a dot stands for.
    fn declared_by(&self, word: &SyntaxToken) -> Option<Declared> {
        let place = self.at(word)?;
        if place.file != self.id {
            return self.declared(place);
        }
        // An import of this file gives the word to a module.
        let given = self
            .tree
            .token_at_offset(place.range.start())
            .right_biased()?;
        if !is_in_import(&given) {
            return self.declared(place);
        }
        let module = self.words.get(word.text())?;
        Some(Declared {
            module: module.clone(),
            name: word.text().to_owned(),
            what: What::Module,
        })
    }

    /// The words of the library before a name, the first one first.
    fn words_before(&self, token: &SyntaxToken) -> Vec<Before> {
        let mut words = Vec::new();
        let mut at = token.clone();
        while let Some(dot) = declared::before(&at).filter(|dot| dot.kind() == SyntaxKind::Dot)
            && let Some(word) = declared::before(&dot)
            && let Some(declared) = self.declared_by(&word)
            && matches!(declared.what, What::Module | What::Alone)
        {
            at = word.clone();
            words.push(Before {
                token: word,
                declared,
            });
        }
        words.reverse();
        words
    }

    fn change_label(
        &self,
        changes: &mut Changes,
        found: &Use,
        declared: &Declared,
        function: &str,
    ) {
        let table = self.renaming.table;
        let Some(new) = table.label_of(&declared.module, function, &declared.name) else {
            return;
        };
        let mut end = usize::from(found.range.end());
        if found.takes_colon() {
            let rest = self.text().get(end..).unwrap_or_default();
            end += rest.find(':').map_or(0, |colon| colon + 1);
        }
        let text = found.renamed(&declared.name, new);
        changes.edit(found.range.start().into(), end, text);
    }

    fn change_name(&self, changes: &mut Changes, needs: &mut Needs, found: &Use, named: &Before) {
        let Before { token, declared } = named;
        let words = self.words_before(token);
        let first = words.first().map_or(token, |word| &word.token);
        let (start, end) = (first.text_range().start(), token.text_range().end());
        let (start, end) = (usize::from(start), usize::from(end));
        let line = self.line(declared);
        if let Some(why) = line.as_ref().and_then(|line| line.by_hand.as_ref()) {
            let Declared { module, name, .. } = declared;
            let owner = match &declared.what {
                What::Member(owner) => format!("{owner}."),
                What::Module | What::Alone | What::Function(_) | What::Label(_) => String::new(),
            };
            changes.note(start, format!("{module}.{owner}{name}: {why}"));
        }
        let target = line.as_ref().and_then(|line| line.target.as_ref());
        if line.is_some() && target.is_none() {
            needs.keep(words.first().map_or(declared, |word| &word.declared));
            return;
        }
        let is_after_value = words.is_empty()
            && declared::before(token).is_some_and(|before| before.kind() == SyntaxKind::Dot);
        let becomes = if is_after_value {
            target.map(|target| Becomes {
                words: vec![target.name.clone()],
                needs: None,
            })
        } else if found.place.file == self.id {
            Some(self.in_its_own_file(declared, &words))
        } else {
            self.becomes(declared, target, &words)
        };
        let Some(becomes) = becomes else {
            needs.keep(words.first().map_or(declared, |word| &word.declared));
            return;
        };
        if let Some((module, name)) = becomes.needs {
            needs.add(&module, name.as_deref());
            if name.is_none() && self.has_variable(&becomes.words) {
                let text = format!("a variable has the name of the module `{module}`");
                changes.note(start, text);
            }
        }
        let new = becomes.words.join(".");
        // `{ size }` stays short if the field keeps its name.
        if words.is_empty() && new == declared.name {
            return;
        }
        let new = if words.is_empty() {
            found.renamed(&declared.name, &new)
        } else {
            new
        };
        if self.text().get(start..end) != Some(&new) {
            changes.edit(start, end, new);
        }
    }

    /// What the table says about a name.
    pub(super) fn line(&self, declared: &Declared) -> Option<Line> {
        let table = self.renaming.table;
        match &declared.what {
            What::Module | What::Label(_) => None,
            What::Alone | What::Function(_) => table.name(&declared.module, &declared.name),
            What::Member(owner) => table.member(&declared.module, owner, &declared.name),
        }
    }

    /// What a name becomes in the file that declares it, which needs no import.
    fn in_its_own_file(&self, declared: &Declared, words: &[Before]) -> Becomes {
        let words = words.iter().map(|word| &word.declared);
        let words = words.chain([declared]).map(|declared| {
            let target = self.line(declared).and_then(|line| line.target);
            target.map_or_else(|| declared.name.clone(), |target| target.name)
        });
        Becomes {
            words: words.collect(),
            needs: None,
        }
    }

    /// What a name with the words before it becomes. `None` if it stays as it is.
    fn becomes(
        &self,
        declared: &Declared,
        target: Option<&Target>,
        words: &[Before],
    ) -> Option<Becomes> {
        let is_after_module = |word: &Before| word.declared.what == What::Module;
        let form = if words.first().is_some_and(is_after_module) {
            Form::AfterModule
        } else {
            Form::Alone
        };
        let owner = words
            .last()
            .filter(|word| word.declared.what == What::Alone)
            .map(|word| &word.declared);
        let Some(target) = target else {
            // Only the type or effect before it has another name.
            let owner = owner?;
            let of = self.line(owner)?.target?;
            return Some(self.after_type(&of, &declared.name, form));
        };
        if let Some(owner) = &target.owner {
            let is_bare = words.is_empty() && matches!(declared.what, What::Member(_));
            if is_bare {
                return Some(Becomes {
                    words: vec![target.name.clone()],
                    needs: None,
                });
            }
            let of = Target {
                module: target.module.clone(),
                owner: None,
                name: owner.clone(),
            };
            return Some(self.after_type(&of, &target.name, form));
        }
        if declared.what == What::Alone {
            return Some(self.alone(target, form));
        }
        Some(self.function(declared, target, owner, form))
    }

    /// A call of a function that has no value before it: its type or its module comes first.
    fn function(
        &self,
        declared: &Declared,
        target: &Target,
        owner: Option<&Declared>,
        form: Form,
    ) -> Becomes {
        let Target { module, name, .. } = target;
        let of = match &declared.what {
            What::Function(of) => of.as_deref(),
            What::Module | What::Alone | What::Member(_) | What::Label(_) => None,
        };
        let written = self.renaming.new.written(module, name);
        let ty = match (&written, owner, of) {
            (Written::WithType(ty), _, _) => Some(Target {
                name: ty.clone(),
                ..target.clone()
            }),
            // The type that the code has before it already.
            (_, Some(owner), _) if matches!(declared.what, What::Function(_)) => {
                Some(self.new_type(&owner.module, &owner.name))
            }
            (Written::Unknown, None, Some(of)) => Some(self.new_type(&declared.module, of)),
            (Written::Unknown | Written::WithModule, _, _) => None,
        };
        // An operation that is a function now is called with the name of its module.
        let form = if owner.is_some() {
            Form::AfterModule
        } else {
            form
        };
        match ty {
            Some(ty) => self.after_type(&ty, name, Form::Alone),
            None => self.alone(target, form),
        }
    }

    /// The new place of a type.
    fn new_type(&self, module: &str, name: &str) -> Target {
        let line = self.renaming.table.name(module, name);
        let target = line.and_then(|line| line.target);
        target.unwrap_or_else(|| Target {
            module: if is_known(name) {
                "prelude".to_owned()
            } else {
                module.to_owned()
            },
            owner: None,
            name: name.to_owned(),
        })
    }

    /// Whether the word before the dot is the name of a variable in the file.
    fn has_variable(&self, words: &[String]) -> bool {
        let names = self.tree.descendants().filter(|node| {
            matches!(
                node.kind(),
                SyntaxKind::BindPat | SyntaxKind::Param | SyntaxKind::RecordPatField
            )
        });
        let mut names = names.flat_map(|node| {
            let tokens = asterion_syntax::child_tokens(&node);
            tokens.collect::<Vec<_>>()
        });
        words
            .first()
            .is_some_and(|word| names.any(|name| name.text() == word))
    }

    /// `Clock.now`, or `time.Clock.now` if the code wrote the module.
    fn after_type(&self, of: &Target, name: &str, form: Form) -> Becomes {
        let mut becomes = self.alone(of, form);
        becomes.words.push(name.to_owned());
        becomes
    }

    /// A name that stands alone, or after its module.
    fn alone(&self, target: &Target, form: Form) -> Becomes {
        let Target { module, name, .. } = target;
        if new_library::is_everywhere(module) {
            return Becomes {
                words: vec![name.clone()],
                needs: None,
            };
        }
        if form == Form::AfterModule {
            let alias = self.aliases.get(module).map(String::as_str);
            let word = alias
                .or_else(|| module.rsplit('/').next())
                .unwrap_or(module);
            return Becomes {
                words: vec![word.to_owned(), name.clone()],
                needs: Some((module.clone(), None)),
            };
        }
        Becomes {
            words: vec![name.clone()],
            needs: Some((module.clone(), Some(name.clone()))),
        }
    }
}

fn is_in_import(token: &SyntaxToken) -> bool {
    let mut around = token.parent_ancestors();
    around.any(|node| node.kind() == SyntaxKind::Import)
}

/// Whether every module knows a type of the library, such as `Array`.
fn is_known(name: &str) -> bool {
    library::FUNCTIONS_OF.iter().any(|known| known.name == name)
}
