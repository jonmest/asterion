//! What a type is that the client has not met: an enum, an array of one, a type with a rule. The
//! server is asked for it once.

use std::collections::BTreeMap;
use std::sync::Arc;

use asterion_runtime_database::Value;

use super::ask;
use super::link::Connection;
use super::memory::Memory;
use super::reading::Reading;
use crate::problems::Trouble;
use crate::value::{Form, Type};
use crate::wire::Given;

/// The types with some numbers, and those inside of them.
const KINDS: &str = "with recursive needed (number) as (
  select unnest($1::pg_catalog.oid[])
  union
  select case when t.typtype = 'd' then t.typbasetype else t.typelem end
  from pg_catalog.pg_type t join needed on t.oid = needed.number
  where t.typtype = 'd' or (t.typcategory = 'A' and t.typelem <> 0)
)
select t.oid, t.typname, t.typtype, t.typcategory, t.typbasetype, t.typelem
from pg_catalog.pg_type t join needed on t.oid = needed.number";

/// How deep a type can be inside of others.
const DEEPEST: usize = 32;

/// A type as the server lists it.
struct Listed {
    name: String,
    kind: String,
    category: String,
    base: u32,
    element: u32,
}

/// Asks for the types with these numbers and remembers them.
pub(super) async fn learn(
    connection: &mut Connection,
    memory: &Memory,
    numbers: &[u32],
) -> Result<(), Trouble> {
    let unknown: Vec<String> = numbers
        .iter()
        .filter(|number| memory.types(&[**number]).is_none())
        .map(u32::to_string)
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    let list = format!("{{{}}}", unknown.join(","));
    ask::begin(connection, KINDS, &[Given::Text(list.into())])?;
    connection.send().await?;
    // The question is not the work itself, which came as far as before.
    let stage = connection.stage;
    let mut reading = Reading::default();
    reading.read(connection, memory, None).await?;
    connection.stage = stage;
    let listed: BTreeMap<u32, Listed> = reading.rows.iter().filter_map(|row| listed(row)).collect();
    for &number in numbers {
        if memory.types(&[number]).is_none() {
            memory.learn(number, made(number, &listed, memory, 0));
        }
    }
    Ok(())
}

fn listed(row: &[Value]) -> Option<(u32, Listed)> {
    let [
        Value::Whole(number),
        Value::Text(name),
        Value::Text(kind),
        Value::Text(category),
        Value::Whole(base),
        Value::Whole(element),
    ] = row
    else {
        return None;
    };
    let listed = Listed {
        name: name.to_string(),
        kind: kind.to_string(),
        category: category.to_string(),
        base: u32::try_from(*base).ok()?,
        element: u32::try_from(*element).ok()?,
    };
    Some((u32::try_from(*number).ok()?, listed))
}

/// The type with this number.
fn made(number: u32, listed: &BTreeMap<u32, Listed>, memory: &Memory, depth: usize) -> Arc<Type> {
    if let Some(known) = memory.types(&[number]).and_then(|mut known| known.pop()) {
        return known;
    }
    let found = listed.get(&number).filter(|_| depth < DEEPEST);
    let Some(found) = found else {
        return Arc::new(Type::other(format!("oid {number}")));
    };
    let name = found.name.clone();
    Arc::new(match (found.kind.as_str(), found.category.as_str()) {
        ("e", _) => Type {
            name,
            form: Form::Enum,
        },
        ("d", _) => Type {
            name,
            form: Form::Domain(made(found.base, listed, memory, depth + 1)),
        },
        (_, "A") if found.element != 0 => made(found.element, listed, memory, depth + 1).array(),
        // An extension that comes with Postgres, whose values are text.
        _ if name == "citext" => Type {
            name,
            form: Form::Text,
        },
        _ => Type::other(name),
    })
}
