use sha2::{Digest, Sha256};

fn main() {
    let size = rounds::size();
    rounds::run(|| {
        let mut bytes = b"start".to_vec();
        for _ in 0..size {
            bytes = Sha256::digest(&bytes).to_vec();
        }
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    });
}
