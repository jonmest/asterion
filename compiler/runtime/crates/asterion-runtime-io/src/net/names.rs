//! Finding the addresses of a host by its name, for every client (PRG-16, PRG-17, PRG-28). The function of the
//! system blocks a thread, for ten seconds and more if no name server answers, also when nobody waits
//! for the answer any more. Files and databases wait for the same threads, so only a part of them looks names up,
//! and all who ask for one name at the same time wait for one answer.

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::io;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::{Mutex, PoisonError};

use tokio::sync::{Semaphore, watch};

use crate::reactor;

/// How many names are looked up at the same time. Tokio has 512 threads for work that blocks.
const AT_ONCE: usize = 128;

static FREE: Semaphore = Semaphore::const_new(AT_ONCE);

/// Why a name has no address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// The name servers do not know it.
    NoSuchName,
    /// No name server gave an answer, so nobody knows.
    NoAnswer,
}

impl Display for Unknown {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Unknown::NoSuchName => "there is no server with this name",
            Unknown::NoAnswer => "its address was not found, because no name server answered",
        })
    }
}

type Found = Result<Vec<IpAddr>, Unknown>;

/// Has what comes out once it is there.
type Answer = watch::Receiver<Option<Found>>;

/// The names that are looked up now, with what comes out.
static GOING: Mutex<BTreeMap<String, Answer>> = Mutex::new(BTreeMap::new());

/// The addresses of a host, which is a name or an address, with `port`. There is at least one.
///
/// # Errors
/// If the name has none.
pub async fn look_up(host: &str, port: u16) -> Result<Vec<SocketAddr>, Unknown> {
    let addresses = match host.parse::<IpAddr>() {
        Ok(address) => vec![address],
        Err(_) => shared(host).await?,
    };
    let with_port = addresses
        .into_iter()
        .map(|address| SocketAddr::new(address, port));
    Ok(with_port.collect())
}

/// Waits for the answer to a name that somebody else asks for already, or asks for it.
async fn shared(host: &str) -> Found {
    let mut answer = {
        let mut going = GOING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(answer) = going.get(host) {
            answer.clone()
        } else {
            let (sender, answer) = watch::channel(None);
            going.insert(host.to_owned(), answer.clone());
            reactor::begin(ask(host.to_owned(), sender));
            answer
        }
    };
    let found = answer.wait_for(Option::is_some).await;
    found
        .ok()
        .and_then(|found| found.clone())
        .unwrap_or(Err(Unknown::NoAnswer))
}

/// Asks the system once it is the turn of this name, and tells everybody who waits.
async fn ask(host: String, sender: watch::Sender<Option<Found>>) {
    let Ok(_turn) = FREE.acquire().await else {
        return;
    };
    {
        // Whoever asked can be gone by now. The table holds one receiver itself.
        let mut going = GOING.lock().unwrap_or_else(PoisonError::into_inner);
        if sender.receiver_count() <= 1 {
            going.remove(&host);
            return;
        }
    }
    let name = host.clone();
    let asked = reactor::tokio()
        .spawn_blocking(move || of_system(&name))
        .await;
    let found = asked.unwrap_or(Err(Unknown::NoAnswer));
    let mut going = GOING.lock().unwrap_or_else(PoisonError::into_inner);
    going.remove(&host);
    sender.send_replace(Some(found));
}

/// What the system says. It blocks the thread.
fn of_system(host: &str) -> Found {
    let found: Vec<IpAddr> = (host, 0)
        .to_socket_addrs()
        .map_err(|error| why(&error))?
        .map(|address| address.ip())
        .collect();
    if found.is_empty() {
        return Err(Unknown::NoSuchName);
    }
    Ok(found)
}

/// The library of C has a number for this, of which Rust keeps only the text.
fn why(error: &io::Error) -> Unknown {
    if error.to_string().ends_with("Try again") {
        Unknown::NoAnswer
    } else {
        Unknown::NoSuchName
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::time::Duration;

    use tokio::{task, time};

    use super::{AT_ONCE, FREE, GOING, Unknown, look_up, why};
    use crate::reactor;

    // [PRG-17]
    #[test]
    fn a_name_is_looked_up_when_there_is_a_place_and_once_for_all_who_ask() {
        let all_places = u32::try_from(AT_ONCE).unwrap();
        reactor::tokio().block_on(async {
            let places = FREE.acquire_many(all_places).await.unwrap();
            // An address needs none.
            assert_eq!(look_up("::1", 82).await.unwrap()[0].port(), 82);
            let short = Duration::from_millis(50);
            assert!(
                time::timeout(short, look_up("localhost", 80))
                    .await
                    .is_err()
            );
            let other = reactor::begin_for(look_up("localhost", 81));
            task::yield_now().await;
            assert_eq!(GOING.lock().unwrap().len(), 1);
            drop(places);
            assert_eq!(look_up("localhost", 80).await.unwrap()[0].port(), 80);
            assert_eq!(other.await.unwrap().unwrap()[0].port(), 81);
            assert!(GOING.lock().unwrap().is_empty());
        });
    }

    // [PRG-16]
    #[test]
    fn a_name_that_nobody_knows_is_not_one_without_an_answer() {
        let of = |text: &str| why(&io::Error::other(text.to_owned()));
        let before = "failed to lookup address information";
        assert_eq!(of(&format!("{before}: Try again")), Unknown::NoAnswer);
        let missing = of(&format!("{before}: Name does not resolve"));
        assert_eq!(missing, Unknown::NoSuchName);
    }
}
