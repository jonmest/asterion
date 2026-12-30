//! Aliases of types from other packages, as when a type moves into a shared package.

use crate::files::packages::helpers::{self, manifest};
use crate::program;

const SHARED: &str = "import std/encoding with Decode, Encode

pub type Status =
  | Open
  | Closed { by: i32 }
  deriving (Eq, Debug, Encode(tag: \"type\"), Decode(tag: \"type\"))

pub type View = { id: i32, status: Status } deriving (Eq, Debug, Encode, Decode)

pub trait Describe {
  fn describe(self) -> String
}

impl Describe for View {
  fn describe(self) -> String { \"view ${self.id}\" }
}

pub fn make(id: i32) -> View { View { id, status: Open } }
";

const FORMS: &str = "import shared

pub type Status = shared.Status
pub type View = shared.View
pub type Card = shared.View
";

const MAIN: &str = "import forms with Card, Status, View
import shared
import std/encoding with Decode, Encode\nimport std/encoding/json

type Page = { views: Array[View], first: Status } deriving (Eq, Debug, Encode, Decode)

fn bare(status: Status) -> i32 {
  match status {
    Open => 0
    Closed { by } => by
  }
}

fn qualified(status: forms.Status) -> i32 {
  match status {
    forms.Status.Open => 0
    Status.Closed { by } => by
  }
}

fn same(view: shared.View) -> Card { view }

test \"variants\" {
  let open: Status = Open
  assert(open == Status.Open && forms.Status.Closed { by: 2 } == shared.Status.Closed { by: 2 })
  assert(bare(Closed { by: 3 }) == 3 && qualified(Status.Closed { by: 4 }) == 4)
}

test \"records\" {
  let view = View { id: 1, status: Open }
  assert(same(view) == shared.make(1) && { view with id: 2 }.id == 2)
  let View { id, .. } = Card { id: 3, status: Open }
  assert(id == 3)
}

test \"functions and traits\" {
  assert(View.make(4).id == 4 && Card.make(5).describe() == \"view 5\")
}

test \"json and debug\" {
  let page = Page { views: [View { id: 1, status: Open }], first: Closed { by: 2 } }
  let back: Result[Page, encoding.DecodeError] = json.decode(json.encode(page))
  assert(back == Ok(page))
  assert(Card { id: 1, status: Open }.debug() == \"View { id: 1, status: Open }\")
}
";

// [TYP-13], [TYP-40]
#[test]
fn an_alias_of_a_type_from_another_package_is_that_type() {
    let folder = helpers::folder_with(
        "packages_aliases",
        &[
            ("app/asterion.toml", &manifest("app", &["shared"])),
            ("app/src/forms.ast", FORMS),
            ("app/src/main.ast", MAIN),
            ("shared/asterion.toml", &manifest("shared", &[])),
            ("shared/src/lib.ast", SHARED),
        ],
    );
    let app = folder.join("app");
    let output = program::asterion(&["test", app.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let lines = [
        "ok main: variants",
        "ok main: records",
        "ok main: functions and traits",
        "ok main: json and debug",
        "4 of 4 tests passed",
    ];
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        lines.join("\n") + "\n"
    );
}
