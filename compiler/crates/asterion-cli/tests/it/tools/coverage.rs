//! `asterion test --coverage`.

use crate::commands;
use crate::files::folder;

const CART: &str = "pub effect Shop {
  fn price(item: String) -> i32
  fn close() -> Unit
}

pub type Kind = Tea | Milk | Bread

pub fn total(kinds: Array[Kind]) -> i32 does Shop {
  let mut sum = 0
  for kind in kinds {
    sum = sum + match kind {
      Tea => Shop.price(\"tea\")
      Milk => 2
      Bread =>
        3
    }
  }
  if sum > 100 {
    Shop.close()
  }
  sum
}

fn never(numbers: Array[i32]) -> Array[i32] {
  numbers.map(fn(number) {
    number + 1
  })
}

pub fn stops() -> Unit {
  assert(1 == 1)
  panic(\"it stops\")
}

test \"a sum\" {
  let sum = handle { total([Tea, Milk]) } {
    Shop.price(_) => resume(5)
    Shop.close() => 0
  }
  assert(sum == 7)
}

test \"it ends\" { stops() }
";

// [CMD-03]
#[test]
fn the_lines_that_no_test_reaches_are_shown_and_written_for_other_programs() {
    let folder = folder::empty("coverage");
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"shop\"\n",
    );
    folder::write(&folder.join("src/cart.ast"), CART);
    folder::write(
        &folder.join("src/cart_test.ast"),
        "test \"t\" { assert(true) }\n",
    );
    let outcome = commands::asterion(&["test", "--coverage"], &folder);
    // A test that fails has reached lines as well.
    assert_eq!(outcome.code, Some(1), "{}", outcome.errors);
    let (tests, table) = outcome.output.split_once("\n\n").unwrap();
    assert!(tests.ends_with("2 of 3 tests passed"), "{tests}");
    let file = folder.join("src/cart.ast").display().to_string();
    let lines: Vec<_> = table.lines().collect();
    let expected = format!("{file}   69%  9 of 13  missed: 15, 19, 25-26");
    assert_eq!(
        lines,
        [
            expected.as_str(),
            &format!("{:width$}   69%  9 of 13", "all files", width = file.len())
        ]
    );

    let lcov = String::from_utf8(folder::read(&folder.join("dist/lcov.info"))).unwrap();
    assert!(
        lcov.starts_with(&format!("SF:{file}\nDA:9,1\nDA:10,1\nDA:11,1\n")),
        "{lcov}"
    );
    assert!(lcov.contains("\nDA:15,0\n") && lcov.ends_with("\nLF:13\nLH:9\nend_of_record\n"));

    let page = commands::asterion(&["test", "--coverage", "--target", "browser"], &folder);
    let message =
        "`--coverage` works only for native programs, and these tests run as JavaScript\n";
    assert!(page.errors.starts_with(message), "{}", page.errors);
}
