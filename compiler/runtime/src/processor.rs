//! Whether this processor can run compiled code (decision 0122).
//!
//! Compiled code uses instructions that x86-64 processors have since 2013 or 2015. On an older one, the first of them would
//! end the program with a signal that says nothing. So the start asks the processor first. The runtime library itself uses
//! none of them before that, because it is built for every x86-64 processor.

use std::env;

use asterion_abi::X64_NEEDS;

/// What to say if this processor cannot run compiled code.
pub(crate) fn problem() -> Option<String> {
    if cfg!(target_arch = "x86_64") {
        // A test says so what this processor shall not have.
        let without = env::var("ASTERION_WITHOUT").ok();
        problem_with(|needed| without.as_deref() != Some(needed) && has(needed))
    } else {
        None
    }
}

fn problem_with(has: impl Fn(&str) -> bool) -> Option<String> {
    let missing: Vec<&str> = X64_NEEDS
        .into_iter()
        .filter(|needed| !has(needed))
        .collect();
    if missing.is_empty() {
        return None;
    }
    Some(format!(
        "this program needs a newer processor: of the level x86-64-v3, as Intel makes them since 2013 and AMD since 2015. \
         This one does not have {}",
        missing.join(", ")
    ))
}

/// Whether this processor has some instructions. One that is not known here is missing.
#[cfg(target_arch = "x86_64")]
fn has(needed: &str) -> bool {
    match needed {
        "sse3" => is_x86_feature_detected!("sse3"),
        "ssse3" => is_x86_feature_detected!("ssse3"),
        "sse4.1" => is_x86_feature_detected!("sse4.1"),
        "sse4.2" => is_x86_feature_detected!("sse4.2"),
        "popcnt" => is_x86_feature_detected!("popcnt"),
        "cmpxchg16b" => is_x86_feature_detected!("cmpxchg16b"),
        "avx" => is_x86_feature_detected!("avx"),
        "avx2" => is_x86_feature_detected!("avx2"),
        "bmi1" => is_x86_feature_detected!("bmi1"),
        "bmi2" => is_x86_feature_detected!("bmi2"),
        "fma" => is_x86_feature_detected!("fma"),
        "lzcnt" => is_x86_feature_detected!("lzcnt"),
        _ => false,
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn has(_needed: &str) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::{has, problem_with};
    use asterion_abi::X64_NEEDS;

    #[test]
    fn an_older_processor_gives_a_sentence() {
        assert_eq!(problem_with(|_| true), None);
        let said = problem_with(|needed| needed != "avx2" && needed != "fma").unwrap();
        assert!(
            said.starts_with("this program needs a newer processor"),
            "{said}"
        );
        assert!(said.ends_with("This one does not have avx2, fma"), "{said}");
    }

    /// A name that `has` does not know would refuse every processor.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn every_need_is_known() {
        // Every processor that is of the level has all of them.
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("bmi2") {
            for needed in X64_NEEDS {
                assert!(has(needed), "{needed}");
            }
        }
    }
}
