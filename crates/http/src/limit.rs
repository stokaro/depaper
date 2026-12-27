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

    /// Counts an attempt at once, but only an attempt that comes to its end
    /// stays in the count.
    pub fn start(&self, key: K) -> Result<Attempt<'_, K>, Duration>
    where
        K: Clone,
    {
        self.start_with(key, 1)
    }

    /// The same for an attempt that counts as much as several.
    pub fn start_with(&self, key: K, weight: usize) -> Result<Attempt<'_, K>, Duration>
    where
        K: Clone,
    {
        let time = Instant::now();
        self.count_with(key.clone(), weight, time)?;
        Ok(Attempt {
            limit: self,
            key,
            weight,
            time,
            has_ended: false,
        })
    }

    fn take_back(&self, key: &K, weight: usize, time: Instant) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(times) = log.requests.get_mut(key) {
            for _ in 0..weight {
                if let Some(place) = times.iter().rposition(|other| *other == time) {
                    times.remove(place);
                }
            }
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
        self.count_with(key, 1, now)
    }

    fn count_with(&self, key: K, weight: usize, now: Instant) -> Result<(), Duration> {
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
        let most = usize::try_from(self.rate.count).unwrap_or(usize::MAX);
        let too_many = (times.len() + weight).saturating_sub(most);
        if too_many > 0 {
            // So many of the old ones have to go first.
            let last = times.get(too_many - 1).map_or(now, |last| *last);
            return Err(self.rate.period.saturating_sub(now.duration_since(last)));
        }
        times.extend(std::iter::repeat_n(now, weight));
        Ok(())
    }
}

/// An attempt that has not ended yet. It leaves the count when it is dropped,
/// for example because of an error or because the client is gone.
#[derive(Debug)]
#[must_use]
pub(crate) struct Attempt<'a, K: Eq + Hash> {
    limit: &'a Limit<K>,
    key: K,
    weight: usize,
    time: Instant,
    has_ended: bool,
}

impl<K: Eq + Hash> Attempt<'_, K> {
    /// From now on it counts.
    pub fn end(mut self) {
        self.has_ended = true;
    }
}

impl<K: Eq + Hash> Drop for Attempt<'_, K> {
    fn drop(&mut self) {
        if !self.has_ended {
            self.limit.take_back(&self.key, self.weight, self.time);
        }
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
    fn only_an_attempt_that_has_ended_stays_in_the_count() {
        let limit = Limit::new(Rate {
            count: 2,
            period: 3600 * SECOND,
        });
        let times = || {
            let log = limit.log.lock().unwrap();
            log.requests.get(&1).cloned().unwrap_or_default()
        };
        let first = limit.start(1).unwrap();
        std::thread::sleep(Duration::from_millis(1));
        let second = limit.start(1).unwrap();
        // They count from the beginning.
        assert!(limit.start(1).is_err());
        let time = second.time;
        second.end();
        drop(first);
        assert_eq!(times(), [time]);

        let third = limit.start(1).unwrap();
        limit.forget(&1);
        drop(third);
        drop(limit.start(1).unwrap());
        assert!(limit.log.lock().unwrap().requests.is_empty());
    }

    #[test]
    fn an_attempt_can_count_several_times() {
        let limit = Limit::new(Rate {
            count: 5,
            period: 10 * SECOND,
        });
        let start = Instant::now();
        limit.count_with(1, 2, start).unwrap();
        limit.count_with(1, 2, start + SECOND).unwrap();
        // Three need two more places, and four need three.
        let wait = |weight| limit.count_with(1, weight, start + 2 * SECOND);
        assert_eq!(wait(3), Err(8 * SECOND));
        assert_eq!(wait(4), Err(9 * SECOND));
        wait(1).unwrap();
        limit.forget(&1);
        drop(limit.start_with(1, 5).unwrap());
        limit.start_with(1, 5).unwrap().end();
        assert!(limit.start(1).is_err());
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
