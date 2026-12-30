trait State {
    fn get(&self) -> i64;
    fn set(&mut self, value: i64);
}

struct Kept(i64);

impl State for Kept {
    fn get(&self) -> i64 {
        self.0
    }

    fn set(&mut self, value: i64) {
        self.0 = value;
    }
}

fn count_down(state: &mut dyn State) -> i64 {
    let mut steps = 0;
    while state.get() > 0 {
        let value = state.get();
        state.set(value - 1 - value % 3);
        steps += 1;
    }
    steps
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| count_down(&mut Kept(size)).to_string());
}
