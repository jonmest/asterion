//! Reading and discarding parts of bodies without making the arrays of the program.

use asterion_runtime_io::handles;
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use crate::problems::HttpProblem;
use crate::server::answers::Asked;

use super::{CLOSED, End, Of, OfRequest, READ, Readable, Reading, next, next_with_patience};

/// `HttpServer.discard_request(arrival, count)`: reads and throws away up to `count` bytes of
/// the body of a request of a server, and gives how many. It makes no array of bytes, so a body
/// that is refused or too large costs no temporary array of eight bytes for each byte.
pub fn discard(stream: u64, count: u64) -> Pair {
    if let Some(stop) = reactor::stops() {
        return stop;
    }
    let asked = handles::find::<Asked>(stream);
    let readable = match &asked {
        Some(asked) => asked.body.lock().clone(),
        None => handles::find(stream).map_or(Readable::Closed, Readable::Open),
    };
    let found = match readable {
        Readable::Open(found) => found,
        Readable::Nothing => return results::answer(Waited::Done(()), |()| results::ok_number(0)),
        Readable::Closed => return failure::raised(CLOSED),
    };
    if count == 0 {
        return results::answer(Waited::Done(()), |()| results::ok_number(0));
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let waited = reactor::wait(Work::BodyRead, async move {
        let mut reading = found.reading.lock().await;
        let dropped = match &found.of {
            Of::Request(Some(of)) => {
                discard_request(&mut reading, count, of, asked.as_deref()).await
            }
            _ => discard_next(&mut reading, count).await,
        };
        dropped.map_err(|problem| (problem, found.about.clone()))
    });
    results::answer(waited, |read| match read {
        Ok(dropped) => results::ok_number(u64::try_from(dropped).unwrap_or(u64::MAX)),
        Err((problem, about)) => problem.failure(&about),
    })
}

/// Reads and throws away the next bytes of the body of the request `asked`, with its patience.
pub(super) async fn discard_request(
    reading: &mut Reading,
    count: usize,
    of: &OfRequest,
    asked: Option<&Asked>,
) -> Result<usize, HttpProblem> {
    if reading.end == End::Told && reading.came > 0 {
        return Err(HttpProblem::Other(READ.to_owned()));
    }
    let mut left = count;
    let mut dropped = 0usize;
    while left > 0 {
        let part = next_with_patience(reading, left, of, asked).await?;
        if part.is_empty() {
            reading.end = End::Told;
            return Ok(dropped);
        }
        let len = part.len();
        dropped = dropped.saturating_add(len);
        left = left.saturating_sub(len);
    }
    Ok(dropped)
}

/// Reads and throws away the next bytes of a body that has no patience of a server request.
async fn discard_next(reading: &mut Reading, count: usize) -> Result<usize, HttpProblem> {
    let mut left = count;
    let mut dropped = 0usize;
    while left > 0 {
        let part = next(reading, left).await?;
        if part.is_empty() {
            return Ok(dropped);
        }
        let len = part.len();
        dropped = dropped.saturating_add(len);
        left = left.saturating_sub(len);
    }
    Ok(dropped)
}
