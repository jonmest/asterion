use std::rc::Rc;

use Expression::{Logarithm, Number, Power, Product, Sum, Variable};

enum Expression {
    Number(i64),
    Variable,
    Sum(Shared, Shared),
    Product(Shared, Shared),
    Power(Shared, Shared),
    Logarithm(Shared),
}

/// New expressions share parts with the old ones.
type Shared = Rc<Expression>;

fn sum(one: Shared, other: Shared) -> Shared {
    match (&*one, &*other) {
        (Number(a), Number(b)) => Rc::new(Number(a + b)),
        (Number(0), _) => other,
        (_, Number(0)) => one,
        _ => Rc::new(Sum(one, other)),
    }
}

fn product(one: Shared, other: Shared) -> Shared {
    match (&*one, &*other) {
        (Number(a), Number(b)) => Rc::new(Number(a * b)),
        (Number(0), _) | (_, Number(0)) => Rc::new(Number(0)),
        (Number(1), _) => other,
        (_, Number(1)) => one,
        _ => Rc::new(Product(one, other)),
    }
}

fn power_of_minus_one(base: &Shared) -> Shared {
    Rc::new(Power(base.clone(), Rc::new(Number(-1))))
}

fn derivative(expression: &Shared) -> Shared {
    match &**expression {
        Number(_) => Rc::new(Number(0)),
        Variable => Rc::new(Number(1)),
        Sum(f, g) => sum(derivative(f), derivative(g)),
        Product(f, g) => sum(
            product(f.clone(), derivative(g)),
            product(g.clone(), derivative(f)),
        ),
        Power(f, g) => product(
            expression.clone(),
            sum(
                product(product(g.clone(), derivative(f)), power_of_minus_one(f)),
                product(Rc::new(Logarithm(f.clone())), derivative(g)),
            ),
        ),
        Logarithm(f) => product(derivative(f), power_of_minus_one(f)),
    }
}

fn parts(expression: &Expression) -> i64 {
    match expression {
        Number(_) | Variable => 1,
        Sum(f, g) | Product(f, g) | Power(f, g) => parts(f) + parts(g) + 1,
        Logarithm(f) => parts(f) + 1,
    }
}

fn main() {
    let size = rounds::size();
    rounds::run(|| {
        let mut expression = Rc::new(Power(Rc::new(Variable), Rc::new(Variable)));
        for _ in 0..size {
            expression = derivative(&expression);
        }
        parts(&expression).to_string()
    });
}
