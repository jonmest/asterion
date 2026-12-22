//! How implementations of traits look.

use asterion_core::{
    Body, Evidence, Expr, Function, Implementation, Member, Need, Places, Program, Required, Trait,
    TraitFunction, Ty, Used,
};
use asterion_span::{Arena, ItemId, SourceFiles, SymbolTable};
use insta::assert_snapshot;

/// The names of all declarations.
#[derive(Default)]
struct Names(SymbolTable);

impl Names {
    fn id(&self, name: &str) -> ItemId {
        ItemId {
            file: SourceFiles::default().add("main.ast", ""),
            name: self.0.intern(name),
            earlier_duplicates: 0,
        }
    }

    /// A function without parameters.
    fn function(
        &self,
        name: &str,
        type_parameters: &[&str],
        needs: Vec<Need>,
        code: Expr,
    ) -> Function {
        let mut expressions = Arena::default();
        let value = expressions.alloc(code);
        Function {
            id: self.id(name),
            name: name.to_owned(),
            type_parameters: type_parameters.iter().map(ToString::to_string).collect(),
            outer: type_parameters.len(),
            needs,
            fixed: Vec::new(),
            body: Body {
                expressions,
                patterns: Arena::default(),
                variables: Arena::default(),
                parameters: Vec::new(),
                effects: Ty::pure(),
                value,
                places: Places::default(),
            },
        }
    }

    fn used(&self, function: &str, types: &[Ty], evidence: &[Evidence]) -> Used {
        Used {
            function: self.id(function),
            types: types.into(),
            evidence: evidence.into(),
            member: None,
        }
    }

    /// A trait with one function, which has the same name in small letters.
    fn declared(&self, name: &str) -> Trait {
        let of = self.id(name);
        Trait {
            id: of,
            name: name.to_owned(),
            functions: vec![TraitFunction {
                id: self.id(&name.to_lowercase()),
                type_parameters: vec!["Self".to_owned()],
                effects: Ty::pure(),
                needs: vec![Need { parameter: 0, of }],
            }],
            required: Vec::new(),
            types: Vec::new(),
        }
    }

    /// `impl[T: Show] Show for List[T]`
    fn for_lists(&self) -> Implementation {
        let first = Evidence::Parameter {
            position: 0,
            path: Box::default(),
        };
        let item = Ty::Parameter("T".to_owned());
        Implementation {
            id: self.id("impl Show for List[T]"),
            name: "impl Show for List[T]".to_owned(),
            of: self.id("Show"),
            target: Ty::Array(Box::new(item.clone())),
            type_parameters: vec!["T".to_owned()],
            needs: vec![Need {
                parameter: 0,
                of: self.id("Show"),
            }],
            types: Vec::new(),
            functions: vec![Member {
                name: "show".to_owned(),
                wanted: self.id("show"),
                used: self.used("show lists", &[item], &[first]),
            }],
            required: Vec::new(),
        }
    }

    /// `impl Show for Bool`
    fn show_for_bool(&self) -> Implementation {
        Implementation {
            id: self.id("impl Show for Bool"),
            name: "impl Show for Bool".to_owned(),
            of: self.id("Show"),
            target: Ty::Bool,
            type_parameters: Vec::new(),
            needs: Vec::new(),
            types: Vec::new(),
            functions: vec![Member {
                name: "show".to_owned(),
                wanted: self.id("show"),
                used: self.used("show bool", &[], &[]),
            }],
            required: Vec::new(),
        }
    }

    /// `impl Named for Bool`, which uses the function of the trait.
    fn named_for_bool(&self) -> Implementation {
        Implementation {
            id: self.id("impl Named for Bool"),
            name: "impl Named for Bool".to_owned(),
            of: self.id("Named"),
            target: Ty::Bool,
            type_parameters: Vec::new(),
            needs: Vec::new(),
            types: Vec::new(),
            functions: vec![Member {
                name: "named".to_owned(),
                wanted: self.id("named"),
                used: self.used("named", &[Ty::Bool], &[Evidence::Own]),
            }],
            required: vec![Required {
                of: self.id("Show"),
                evidence: Evidence::Implementation {
                    id: self.id("impl Show for Bool"),
                    types: Box::default(),
                    evidence: Box::default(),
                },
            }],
        }
    }

    /// `x.show()`, when only `T: Named` is known about `x`.
    fn call(&self) -> Expr {
        let evidence = Evidence::Parameter {
            position: 0,
            path: [self.id("Show")].into(),
        };
        let item = Ty::Parameter("T".to_owned());
        let mut used = self.used("show", &[item], &[evidence]);
        used.member = Some("show".to_owned());
        Expr::Function(used)
    }
}

// [TYP-20] [TYP-35] [TYP-36]
#[test]
fn implementations() {
    let names = Names::default();
    let need = |name| {
        let of = names.id(name);
        vec![Need { parameter: 0, of }]
    };
    let unit = || Expr::Literal(asterion_core::Literal::Unit);
    let program = Program {
        functions: vec![
            names.function("show lists", &["T"], need("Show"), unit()),
            names.function("show bool", &[], Vec::new(), unit()),
            names.function("named", &["Self"], need("Named"), unit()),
            names.function("through", &["T"], need("Named"), names.call()),
        ],
        traits: vec![names.declared("Show"), names.declared("Named")],
        implementations: vec![
            names.for_lists(),
            names.named_for_bool(),
            names.show_for_bool(),
        ],
        ..Program::default()
    };
    let text = asterion_js::tests(&program, &["./".to_owned()]);
    let (_, code) = text.split_once("\n})();\n").unwrap();
    assert_snapshot!(code);
}
