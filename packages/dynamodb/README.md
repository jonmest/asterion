# dynamodb

A client of DynamoDB, the database of AWS for items under a key. It uses only what `std` gives to everyone: `std/cloud/aws` has the keys and the signatures, and `deriving (Codec)` makes a record an item.

```toml
[dependencies]
dynamodb = { git = "https://github.com/jonmest/asterion", version = "0.1", path = "packages/dynamodb" }
```

```ml
import std/cloud/aws
import std/encoding (Codec)

import dynamodb (Dynamo, DynamoError, expr, key)

type Link = { code: String, url: String, visits: i64, tags: Set[String] } deriving (Eq, Debug, Codec)

fn visit(code: String) -> Option[Link] does Dynamo, Fail[DynamoError] {
  let more = dynamodb.update("links", key("code", code), expr"add visits ${1}")
  dynamodb.write_and_get(more.only_if(expr"attribute_exists(code)"))?
}

fn main() {
  with aws.machine_keys?
  with dynamodb.client(aws.region()?)
  print_line(visit("tea")?.debug())
}
```

## What there is
| To | Write |
|---|---|
| Read items by their keys | `get`, `get_all`, and `transact_get` for some that belong together |
| Change them | `put`, `update`, `delete` make a `Write`, `only_if` gives it a condition, and `write` or `write_and_get` does it |
| Change several, or none | `transact_write([..])`, also with `check` for an item that stays as it is |
| Bring many | `put_all`, `delete_all` |
| Search | `query` with a condition on the key, or `scan`, with `filter`, `index`, `backwards`, `page_size`, `consistent` |
| Go through what is found | `for link: Link in dynamodb.stream(search)? { .. }`, `page` for one page, `count` |
| Make a table for a test | `create_table` |

## Conditions and changes
`expr` is a tag. Each word in it is the name of an attribute, unless it is one of `and`, `or`, `not`, `between`, `in`, `set`, `remove`, `add`, and `delete`, or a function before a `(`. Names and values go to the server apart from the text, so no value can become a part of a condition, and no name can be one of the 573 words that DynamoDB reserves.

An expression in a `${}` becomes a piece of the new one, `join(rules, expr" and ")` puts several together, and `name("a.b")` is the name of an attribute that is no word. A value of a type of your own is `${dynamodb.value(money)}`, or its type has `impl ToExpression`.

## Values
| Asterion | DynamoDB |
|---|---|
| Whole numbers, `f32`, `f64`, `Decimal` | Number, with all digits |
| `String`, `Time`, `Date`, `Uuid` | String |
| `Bool`, `Array[u8]` | Boolean, binary |
| `Set[T]` | A set of strings, numbers, or binary, or a list if `T` becomes something else |
| `Array[T]`, `Map[String, T]` | List, map |
| A record, a value of a sum type | A map, or a string if no variant holds anything, as in JSON |
| `Option[T]` | `T`, or no attribute |

DynamoDB has no empty set, so an empty `Set` is no attribute either, and is read as an empty one again. An item that does not fit fails with `Unreadable`, which has the place, such as `lines[2].price`. An attribute that the type does not have is a mistake too, unless the type says `Codec(unknown: Ignored)`.

## When something fails
A request that was not taken is sent again after a growing pause, 8 times together. When nobody knows whether a request was done, only one is sent again that is the same if it is done twice: a read, a put or a delete without a condition whose old item nobody asked for, and a transaction, which has a token. An update that adds one and whose answer is lost fails with `ConnectionLost` or `TimedOut`, because another try could count twice.

`can_retry` of `std/async` is true only for a failure after which nothing was done, so `async.retry` around a transaction is safe.

## Seeing what happens
`dynamodb/observed` has `logged` for what fails and what is slow, `measured` for numbers, and `traced` for spans, as `std/database/observed` has. They show the operation and the table, and never a key or a value.

## Testing
`answered` runs code against a function from a `Request` to its `Answer`:

```ml
with dynamodb.answered(fn(request) match request {
  Get { keys, .. } if keys == [key("code", "tea")] => dynamodb.found([tea])
  _ => dynamodb.nothing()
})
```

For more than that, DynamoDB runs on your machine: `docker run --rm -p 127.0.0.1:8000:8000 amazon/dynamodb-local`, and `dynamodb.client("eu-north-1", endpoint: Some("http://127.0.0.1:8000"))` with any key.

## Working on it
`asterion test` runs the tests, which play the server. `just check-dynamodb` in the repository runs `checks/`, a program that uses all of it, against DynamoDB in a container.
