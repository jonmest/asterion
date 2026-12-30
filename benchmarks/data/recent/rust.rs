use std::collections::{BTreeMap, HashMap};

struct Entry {
    value: i64,
    used: i64,
}

struct Cache {
    entries: HashMap<i64, Entry>,
    by_use: BTreeMap<i64, i64>,
    clock: i64,
    most: usize,
}

impl Cache {
    fn new(most: usize) -> Self {
        Self {
            entries: HashMap::new(),
            by_use: BTreeMap::new(),
            clock: 0,
            most,
        }
    }

    fn get(&self, key: i64) -> Option<i64> {
        self.entries.get(&key).map(|entry| entry.value)
    }

    fn put(&mut self, key: i64, value: i64) {
        self.clock += 1;
        let used = self.clock;
        if let Some(old) = self.entries.insert(key, Entry { value, used }) {
            self.by_use.remove(&old.used);
        }
        self.by_use.insert(used, key);
        if self.entries.len() > self.most
            && let Some((_, oldest)) = self.by_use.pop_first()
        {
            self.entries.remove(&oldest);
        }
    }
}

fn hits(wanted: &[i64], most: usize) -> i64 {
    let mut cache = Cache::new(most);
    let mut hits = 0;
    for &number in wanted {
        let found = cache.get(number);
        hits += i64::from(found.is_some());
        cache.put(number, found.unwrap_or(number * number));
    }
    hits
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 2000);
    let wanted: Vec<i64> = numbers
        .iter()
        .map(|number| number * number / 2000)
        .collect();
    rounds::run(|| hits(&wanted, 500).to_string());
}
