use base64::Engine;
use base64::prelude::BASE64_STANDARD;

fn main() {
    let numbers = rounds::numbers(rounds::size(), 256);
    let bytes: Vec<u8> = numbers.into_iter().map(|number| number as u8).collect();
    rounds::run(|| {
        let text = BASE64_STANDARD.encode(&bytes);
        let back = BASE64_STANDARD
            .decode(&text)
            .expect("what was just written");
        format!("{}/{}/{}", text.len(), back.len(), back[back.len() / 2])
    });
}
