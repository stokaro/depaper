//! The order in which slow work may use a processor.
//!
//! Everybody can send wrong passwords, and each check needs a processor for a
//! part of a second. So the clients take turns, and for each client the names
//! of the accounts take turns. A program that guesses the password of one name
//! delays another name by a few checks only, also when both come from the same
//! address.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::oneshot::{Receiver, Sender, channel};
use tokio::time::timeout;

use crate::Error;

/// How much work can wait for each slot. A full queue takes about 20 seconds.
const WAITING: usize = 64;

/// After this time the client has probably given up.
const LONGEST: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub(crate) struct Queue(Arc<Mutex<State>>);

#[derive(Debug)]
struct State {
    /// The slots that nobody uses. Work waits only if there are none.
    free: usize,
    most_waiting: usize,
    /// The next turn has the first client, and in it the first name.
    clients: VecDeque<Client>,
}

#[derive(Debug)]
struct Client {
    address: Option<IpAddr>,
    names: VecDeque<Name>,
}

#[derive(Debug)]
struct Name {
    name: String,
    waiting: VecDeque<Sender<Slot>>,
}

/// The right to use one processor. The next work gets it when it is dropped.
#[derive(Debug)]
pub(crate) struct Slot(Queue);

impl Queue {
    pub fn new(slots: usize) -> Self {
        Self(Arc::new(Mutex::new(State {
            free: slots,
            most_waiting: slots * WAITING,
            clients: VecDeque::new(),
        })))
    }

    /// Waits for a slot. If there is too much work, the block of addresses that
    /// waits with most requests loses one of them.
    pub async fn slot(&self, client: Option<IpAddr>, name: &str) -> Result<Slot, Error> {
        let turn = {
            let mut state = self.lock();
            if state.free > 0 {
                state.free -= 1;
                return Ok(Slot(self.clone()));
            }
            state.wait(client, name)
        };
        match timeout(LONGEST, turn).await {
            Ok(Ok(slot)) => Ok(slot),
            _ => Err(Error::Busy),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let next = {
            let mut state = self.0.lock();
            let next = state.next();
            if next.is_none() {
                state.free += 1;
            }
            next
        };
        if let Some(next) = next {
            // If this client has just gone, the new slot is dropped here, and
            // the one after it gets the turn.
            let _ = next.send(Slot(self.0.clone()));
        }
    }
}

impl State {
    fn wait(&mut self, address: Option<IpAddr>, name: &str) -> Receiver<Slot> {
        if self.waiting() == self.most_waiting {
            self.remove_gone();
        }
        let (sender, receiver) = channel();
        let is_client = |client: &Client| client.address == address;
        let client = match self.clients.iter().position(is_client) {
            Some(place) => &mut self.clients[place],
            None => self.clients.push_back_mut(Client {
                address,
                names: VecDeque::new(),
            }),
        };
        let is_name = |known: &Name| known.name == name;
        let place = match client.names.iter().position(is_name) {
            Some(place) => &mut client.names[place],
            None => client.names.push_back_mut(Name {
                name: name.into(),
                waiting: VecDeque::new(),
            }),
        };
        place.waiting.push_back(sender);
        if self.waiting() > self.most_waiting {
            // Between equal ones, the new request is refused, so that the others
            // do not wait in vain.
            let mut blocks = HashMap::<_, usize>::new();
            for client in &self.clients {
                *blocks.entry(client.address.map(block)).or_default() += client.waiting();
            }
            let new = address.map(block);
            let blocks = blocks.into_iter();
            let largest = blocks.max_by_key(|(block, waiting)| (*waiting, *block == new));
            let largest = largest.map(|(block, _)| block);
            let clients = self.clients.iter_mut();
            let clients = clients.filter(|client| Some(client.address.map(block)) == largest);
            let largest = clients.max_by_key(|client| (client.waiting(), is_client(client)));
            let names = largest.into_iter().flat_map(|client| &mut client.names);
            let largest = names.max_by_key(|name| (name.waiting.len(), is_name(name)));
            if let Some(name) = largest {
                name.waiting.pop_back();
            }
            self.remove_gone();
        }
        receiver
    }

    fn next(&mut self) -> Option<Sender<Slot>> {
        self.remove_gone();
        let mut client = self.clients.pop_front()?;
        let mut name = client.names.pop_front()?;
        let next = name.waiting.pop_front();
        if !name.waiting.is_empty() {
            client.names.push_back(name);
        }
        if !client.names.is_empty() {
            self.clients.push_back(client);
        }
        next
    }

    /// Removes the requests that do not wait any more.
    fn remove_gone(&mut self) {
        for client in &mut self.clients {
            for name in &mut client.names {
                name.waiting.retain(|sender| !sender.is_closed());
            }
            client.names.retain(|name| !name.waiting.is_empty());
        }
        self.clients.retain(|client| !client.names.is_empty());
    }

    fn waiting(&self) -> usize {
        self.clients.iter().map(Client::waiting).sum()
    }
}

impl Client {
    fn waiting(&self) -> usize {
        self.names.iter().map(|name| name.waiting.len()).sum()
    }
}

/// One customer of a provider can have 65,536 networks of IPv6, each with an
/// address of its own here. Together they are one block.
fn block(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V4(_) => address,
        IpAddr::V6(address) => {
            let [a, b, c, ..] = address.segments();
            Ipv6Addr::new(a, b, c, 0, 0, 0, 0, 0).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use tokio::task::{JoinHandle, yield_now};

    use super::*;

    fn address(last: u8) -> Option<IpAddr> {
        Some([192, 0, 2, last].into())
    }

    /// Work of a client. It tells its number when it has its turn.
    struct Test {
        queue: Queue,
        done: Arc<Mutex<Vec<u32>>>,
    }

    impl Test {
        fn new() -> Self {
            Self {
                queue: Queue::new(1),
                done: Arc::default(),
            }
        }

        async fn wait(&self, client: u8, name: &str, number: u32) -> JoinHandle<bool> {
            self.wait_from(address(client), name, number).await
        }

        async fn wait_from(
            &self,
            client: Option<IpAddr>,
            name: &str,
            number: u32,
        ) -> JoinHandle<bool> {
            let (queue, done) = (self.queue.clone(), Arc::clone(&self.done));
            let name = name.to_owned();
            let work = tokio::spawn(async move {
                let slot = queue.slot(client, &name).await;
                if slot.is_ok() {
                    done.lock().unwrap().push(number);
                }
                slot.is_ok()
            });
            yield_now().await;
            work
        }

        fn done(&self) -> Vec<u32> {
            self.done.lock().unwrap().clone()
        }
    }

    #[tokio::test]
    async fn clients_and_names_take_turns() {
        let test = Test::new();
        let first = test.queue.slot(address(1), "a").await.unwrap();
        let mut works = Vec::new();
        for (client, name, number) in [
            (1, "a", 1),
            (1, "a", 5),
            (1, "a", 7),
            (1, "b", 3),
            (1, "b", 6),
            (2, "a", 2),
            (2, "a", 4),
        ] {
            works.push(test.wait(client, name, number).await);
        }
        assert!(test.done().is_empty());
        drop(first);
        for work in works {
            assert!(work.await.unwrap());
        }
        assert_eq!(test.done(), [1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(test.queue.lock().free, 1);
    }

    #[tokio::test]
    async fn a_full_queue_refuses_whoever_has_most_requests() {
        let test = Test::new();
        let first = test.queue.slot(None, "").await.unwrap();
        let mut flood = Vec::new();
        for _ in 0..WAITING {
            flood.push(test.wait(1, "a", 0).await);
        }
        // There is no place for more of them, but for each other name.
        assert!(!test.wait(1, "a", 0).await.await.unwrap());
        let same_client = test.wait(1, "b", 1).await;
        let other_client = test.wait(2, "a", 2).await;
        assert_eq!(test.queue.lock().waiting(), WAITING);
        drop(first);
        assert!(same_client.await.unwrap() && other_client.await.unwrap());
        let done = test.done();
        assert!(done[..4].contains(&1) && done[..4].contains(&2), "{done:?}");
        let mut refused = 0;
        for work in flood {
            refused += u32::from(!work.await.unwrap());
        }
        assert_eq!(refused, 2);
    }

    #[tokio::test]
    async fn many_names_do_not_push_out_the_waiting_ones() {
        let test = Test::new();
        let first = test.queue.slot(None, "").await.unwrap();
        let waiting = test.wait(1, "a", 1).await;
        let mut others = Vec::new();
        for number in 0..2 * WAITING {
            others.push(test.wait(1, &number.to_string(), 0).await);
        }
        drop(first);
        assert!(waiting.await.unwrap());
        for (number, other) in others.into_iter().enumerate() {
            assert_eq!(other.await.unwrap(), number < WAITING - 1);
        }
    }

    #[tokio::test]
    async fn many_networks_of_one_customer_do_not_push_out_others() {
        let test = Test::new();
        let first = test.queue.slot(None, "").await.unwrap();
        let mut flood = Vec::new();
        for number in 0..2 * WAITING {
            let network = u16::try_from(number).unwrap();
            let address = Ipv6Addr::new(0x2001, 0xdb8, 1, network, 0, 0, 0, 1);
            let name = number.to_string();
            flood.push(test.wait_from(Some(address.into()), &name, 0).await);
        }
        let mut others = vec![test.wait(1, "a", 1).await];
        let neighbor = Ipv6Addr::new(0x2001, 0xdb8, 2, 0, 0, 0, 0, 1);
        others.push(test.wait_from(Some(neighbor.into()), "b", 1).await);
        drop(first);
        for other in others {
            assert!(other.await.unwrap());
        }
        let mut accepted = 0;
        for work in flood {
            accepted += usize::from(work.await.unwrap());
        }
        assert_eq!(accepted, WAITING - 2);
    }

    #[tokio::test]
    async fn a_client_that_is_gone_has_no_turn() {
        let test = Test::new();
        let first = test.queue.slot(None, "").await.unwrap();
        for _ in 0..WAITING {
            let gone = test.wait(1, "a", 0).await;
            gone.abort();
            assert!(gone.await.is_err());
        }
        let waiting = test.wait(1, "a", 1).await;
        drop(first);
        assert!(waiting.await.unwrap());
        assert_eq!(test.done(), [1]);

        // This one goes away after it has got the slot, but before it can see it.
        let first = test.queue.slot(None, "").await.unwrap();
        {
            let mut gone = pin!(test.queue.slot(None, ""));
            let mut context = Context::from_waker(Waker::noop());
            assert!(matches!(gone.as_mut().poll(&mut context), Poll::Pending));
            drop(first);
        }
        assert_eq!(test.queue.lock().free, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_waits_forever() {
        let test = Test::new();
        let _first = test.queue.slot(None, "").await.unwrap();
        let start = tokio::time::Instant::now();
        let result = test.queue.slot(address(1), "a").await;
        assert!(matches!(result, Err(Error::Busy)));
        assert_eq!(start.elapsed(), LONGEST);
    }
}
