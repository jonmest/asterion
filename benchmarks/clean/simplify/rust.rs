use Expression::{Number, Product, Sum, Variable};

enum Expression {
    Number(i64),
    // Nobody asks here which one it is.
    Variable(#[allow(dead_code)] i64),
    Sum(Box<Expression>, Box<Expression>),
    Product(Box<Expression>, Box<Expression>),
}

fn sum(one: Expression, other: Expression) -> Expression {
    Sum(Box::new(one), Box::new(other))
}

fn product(one: Expression, other: Expression) -> Expression {
    Product(Box::new(one), Box::new(other))
}

fn made(depth: i64, value: i64) -> Expression {
    if depth == 0 {
        if value % 3 == 0 {
            Variable(value % 5)
        } else {
            Number(value % 7)
        }
    } else if depth % 4 == 0 {
        product(made(depth - 1, value + 1), made(depth - 1, value + 2))
    } else {
        sum(
            made(depth - 1, value + 1),
            made(depth - 1, value * 2 % 1000),
        )
    }
}

/// A sum whose last part is a number, taken apart.
fn split(expression: Expression) -> (Option<Expression>, Option<i64>) {
    match expression {
        Number(a) => (None, Some(a)),
        Sum(rest, last) => match *last {
            Number(a) => (Some(*rest), Some(a)),
            last => (Some(Sum(rest, Box::new(last))), None),
        },
        other => (Some(other), None),
    }
}

/// The same with all numbers of a sum or a product at its end.
fn ordered(expression: Expression) -> Expression {
    match expression {
        Sum(one, other) => {
            let (one, other) = (ordered(*one), ordered(*other));
            let is_number = matches!(one, Number(_));
            let ((first, a), (second, b)) = (split(one), split(other));
            match (first, a, second, b) {
                (None, Some(a), None, Some(b)) => Number((a + b) % 1000),
                (None, Some(a), Some(rest), Some(b)) | (Some(rest), Some(a), None, Some(b)) => {
                    sum(rest, Number((a + b) % 1000))
                }
                (Some(first), Some(a), Some(second), Some(b)) => {
                    sum(sum(first, second), Number((a + b) % 1000))
                }
                (None, Some(a), Some(rest), None) if is_number => sum(rest, Number(a)),
                (first, a, second, b) => sum(joined(first, a), joined(second, b)),
            }
        }
        Product(one, other) => match (ordered(*one), ordered(*other)) {
            (Number(a), Number(b)) => Number(a * b % 1000),
            (Number(a), rest) => product(rest, Number(a)),
            (one, other) => product(one, other),
        },
        Number(_) | Variable(_) => expression,
    }
}

/// What `split` took apart.
fn joined(rest: Option<Expression>, last: Option<i64>) -> Expression {
    match (rest, last) {
        (Some(rest), Some(last)) => sum(rest, Number(last)),
        (Some(rest), None) => rest,
        (None, last) => Number(last.unwrap_or(0)),
    }
}

fn parts(expression: &Expression) -> i64 {
    match expression {
        Number(_) | Variable(_) => 1,
        Sum(one, other) | Product(one, other) => parts(one) + parts(other) + 1,
    }
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let expression = made(size, 1);
        let before = parts(&expression);
        format!("{before}/{}", parts(&ordered(expression)))
    });
}
