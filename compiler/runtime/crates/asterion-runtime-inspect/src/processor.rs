//! Where the program uses the processor: `Inspect.processor(time)` (PRG-56).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use asterion_runtime_fibers::threads::{BETWEEN_SAMPLES, Profile, Refused};
use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{bytes, values};
use tokio::time::sleep;

use crate::profile::{Builder, Kind, Step};

/// How often the samples are taken out of the threads, whose room lasts for longer.
const ROUND: Duration = Duration::from_millis(500);

/// What the samples of a profile were, and how often each came.
type Samples = BTreeMap<Vec<u64>, u64>;

/// `Inspect.processor(time)`: waits for `millis` milliseconds, and gives back the profile of what the
/// program did in that time as a `Result`.
#[must_use]
pub fn processor(millis: u64) -> Pair {
    let time = Duration::from_millis(millis);
    let start = Instant::now();
    let waited = reactor::wait(Work::Profile, samples(time));
    results::answer(waited, |samples| match samples {
        Ok(samples) => results::ok_object(bytes::array(&written(&samples, start.elapsed()))),
        Err(refused) => {
            let problem = match refused {
                Refused::Busy => 0,
                Refused::NoTimer => 1,
            };
            results::err(values::fields(problem, &[], 0))
        }
    })
}

/// The samples of the next `time`. If the task is cancelled, this is dropped, and the profile ends.
async fn samples(time: Duration) -> Result<Samples, Refused> {
    let profile = Profile::start()?;
    let mut samples = Samples::new();
    let mut take = || {
        let lost = profile.take(|calls| *samples.entry(calls).or_default() += 1);
        if lost > 0 {
            // A thread that the system held up for seconds: the time is there, the calls are not.
            *samples.entry(vec![0]).or_default() += lost;
        }
    };
    let mut left = time;
    while !left.is_zero() {
        let round = left.min(ROUND);
        sleep(round).await;
        left -= round;
        take();
    }
    drop(profile);
    Ok(samples)
}

fn written(samples: &Samples, time: Duration) -> Vec<u8> {
    let mut builder = Builder::new(Kind::Processor { time });
    for (calls, count) in samples {
        let steps = calls
            .iter()
            .enumerate()
            .map(|(position, call)| match (position, *call) {
                (0, 0) => Step::Named("the runtime library"),
                // The code that the signal interrupted.
                (0, address) => Step::Code(address),
                // The code before the address that a call comes back to is the call.
                (_, after) => Step::Code(after.saturating_sub(1)),
            });
        let nanos = u64::from(BETWEEN_SAMPLES.subsec_nanos());
        builder.add(steps, [*count, count.saturating_mul(nanos)]);
    }
    builder.finish()
}
