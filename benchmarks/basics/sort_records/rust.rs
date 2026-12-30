#[derive(Clone)]
struct Person {
    name: String,
    age: i64,
}

fn person(id: i64) -> Person {
    Person {
        name: format!("name {}", id % 1000),
        age: id % 80,
    }
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000);
    let people: Vec<Person> = numbers.into_iter().map(person).collect();
    rounds::run(|| {
        // The people stay in their order, so what is sorted are references.
        let mut sorted: Vec<&Person> = people.iter().collect();
        sorted.sort_by(|one, other| (one.age, &one.name).cmp(&(other.age, &other.name)));
        let add = |sum: i64, person: &&Person| {
            (sum * 31 + person.age + person.name.len() as i64) % 1000003
        };
        sorted.iter().fold(0, add).to_string()
    });
}
