//! Traits, implementations, and what stops deferred code, as text.

use std::fmt::{self, Display, Formatter};

use asterion_span::ItemId;

use crate::display::types::TypeArguments;
use crate::traits::{Evidence, Implementation, Need, Required, Used};
use crate::tree::{Program, Stopped};

impl Program {
    /// `[T: Show, A]`
    pub(crate) fn type_parameters(&self, names: &[String], needs: &[Need]) -> String {
        if names.is_empty() {
            return String::new();
        }
        let parameters = names.iter().enumerate().map(|(position, name)| {
            let needs = needs.iter().filter(|need| need.parameter == position);
            let traits: Vec<_> = needs.map(|need| self.trait_name(need.of)).collect();
            if traits.is_empty() {
                return name.clone();
            }
            format!("{name}: {}", traits.join(" + "))
        });
        format!("[{}]", parameters.collect::<Vec<_>>().join(", "))
    }

    pub(crate) fn implementation(
        &self,
        f: &mut Formatter<'_>,
        implementation: &Implementation,
    ) -> fmt::Result {
        let Implementation {
            name,
            type_parameters,
            needs,
            types,
            functions,
            required,
            ..
        } = implementation;
        let parameters = self.type_parameters(type_parameters, needs);
        writeln!(f, "{name}{parameters} {{")?;
        for chosen in types {
            writeln!(f, "  type {} = {}", chosen.name, chosen.ty)?;
        }
        for member in functions {
            writeln!(f, "  {} = {}", member.name, self.used(&member.used))?;
        }
        for Required { of, evidence } in required {
            writeln!(
                f,
                "  {} = {}",
                self.trait_name(*of),
                self.evidence(evidence)
            )?;
        }
        f.write_str("}\n")
    }

    /// `print[i32] by {impl Show for i32}`
    pub(crate) fn used(&self, used: &Used) -> String {
        let Used {
            function,
            types,
            evidence,
            member,
        } = used;
        let mut functions = self.functions.iter();
        let found = functions.find(|other| other.id == *function);
        let found = found.map(|function| &function.name);
        let name = member.as_ref().or(found).map_or("?", String::as_str);
        format!(
            "{name}{}{}",
            TypeArguments(types),
            self.all_evidence(evidence)
        )
    }

    pub(crate) fn all_evidence(&self, evidence: &[Evidence]) -> String {
        if evidence.is_empty() {
            return String::new();
        }
        let evidence = evidence.iter().map(|evidence| self.evidence(evidence));
        format!(" by {{{}}}", evidence.collect::<Vec<_>>().join(", "))
    }

    fn evidence(&self, evidence: &Evidence) -> String {
        match evidence {
            Evidence::Parameter { position, path } => {
                let path = path.iter().map(|of| format!(".{}", self.trait_name(*of)));
                format!("#{position}{}", path.collect::<String>())
            }
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                let mut all = self.implementations.iter();
                let found = all.find(|other| other.id == *id);
                let name = found.map_or("?", |found| &found.name);
                format!(
                    "{name}{}{}",
                    TypeArguments(types),
                    self.all_evidence(evidence)
                )
            }
            Evidence::Own => "own".to_owned(),
        }
    }

    fn trait_name(&self, id: ItemId) -> &str {
        let found = self.traits.iter().find(|other| other.id == id);
        found.map_or("?", |found| &found.name)
    }
}

impl Display for Stopped {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Panic => "",
            Self::Ends => " (which a handler can stop)",
            Self::GoesOn => " (which can fail)",
        })
    }
}
