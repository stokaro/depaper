//! Limits how often one client can do something.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use depaper_config::Rate;

/// Remembers the times of the last requests for each key, such as the network
/// of a client.
#[derive(Debug)]
pub(crate) struct Limit<K> {
    rate: Rate,
    log: Mutex<Log<K>>,
}

#[derive(Debug)]
struct Log<K> {
    requests: HashMap<K, VecDeque<Instant>>,
    next_cleaning: Instant,
}

impl<K: Eq + Hash> Limit<K> {
    pub fn new(rate: Rate) -> Self {
        Self {
            rate,
            log: Mutex::new(Log {
                requests: HashMap::new(),
                next_cleaning: Instant::now() + rate.period,
            }),
        }
    }

    /// Counts a request. If there are too many, the error is the time until
    /// the next one is possible.
    pub fn count(&self, key: K) -> Result<(), Duration> {
        self.count_at(key, Instant::now())
    }

    /// Takes the last request out of the count, because the server did not
    /// answer it.
    pub fn take_back(&self, key: &K) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(times) = log.requests.get_mut(key) {
            times.pop_back();
            if times.is_empty() {
                log.requests.remove(key);
            }
        }
    }

    /// Starts from zero for this key.
    pub fn forget(&self, key: &K) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.requests.remove(key);
    }

    fn count_at(&self, key: K, now: Instant) -> Result<(), Duration> {
        let is_old = |time: &Instant| now.duration_since(*time) >= self.rate.period;
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        if now >= log.next_cleaning {
            log.next_cleaning = now + self.rate.period;
            log.requests
                .retain(|_, times| times.back().is_some_and(|time| !is_old(time)));
        }
        let times = log.requests.entry(key).or_default();
        while times.front().is_some_and(is_old) {
            times.pop_front();
        }
        if times.len() >= usize::try_from(self.rate.count).unwrap_or(usize::MAX) {
            let first = times.front().map_or(now, |first| *first);
            return Err(self.rate.period.saturating_sub(now.duration_since(first)));
        }
        times.push_back(now);
        Ok(())
    }
}

/// One customer of a provider has 2^64 addresses of IPv6 or more, so they
/// count together.
pub(crate) fn network(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V4(_) => address,
        IpAddr::V6(address) => {
            let [a, b, c, d, ..] = address.segments();
            Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn each_address_has_its_own_limit() {
        let limit = Limit::new(Rate {
            count: 2,
            period: 10 * SECOND,
        });
        let ip = |text: &str| Some(network(text.parse().unwrap()));
        let start = Instant::now();
        let one = ip("192.0.2.1");
        limit.count_at(one, start).unwrap();
        limit.count_at(one, start + 4 * SECOND).unwrap();
        let wait = limit.count_at(one, start + 5 * SECOND).unwrap_err();
        assert_eq!(wait, 5 * SECOND);
        limit.count_at(ip("192.0.2.2"), start + 5 * SECOND).unwrap();
        // A refused request does not make the wait longer.
        limit.count_at(one, start + 10 * SECOND).unwrap();
        assert!(limit.count_at(one, start + 11 * SECOND).is_err());
        limit.forget(&one);
        limit.count_at(one, start + 11 * SECOND).unwrap();

        limit.count_at(ip("2001:db8::1"), start).unwrap();
        limit.count_at(ip("2001:db8::2"), start).unwrap();
        assert!(limit.count_at(ip("2001:db8::3"), start).is_err());
        limit.count_at(ip("2001:db8:0:1::1"), start).unwrap();
    }

    #[test]
    fn a_request_without_an_answer_does_not_count() {
        let limit = Limit::new(Rate {
            count: 1,
            period: SECOND,
        });
        limit.count(1).unwrap();
        assert!(limit.count(1).is_err());
        limit.take_back(&1);
        assert!(limit.log.lock().unwrap().requests.is_empty());
        limit.count(1).unwrap();
        limit.take_back(&2);
    }

    #[test]
    fn old_addresses_do_not_stay_in_the_memory() {
        let limit = Limit::new(Rate {
            count: 1,
            period: SECOND,
        });
        let start = Instant::now();
        for number in 0..100_u32 {
            let address = IpAddr::V4(number.into());
            limit.count_at(Some(address), start).unwrap();
        }
        limit.count_at(None, start + 5 * SECOND).unwrap();
        assert_eq!(limit.log.lock().unwrap().requests.len(), 1);
    }
}
