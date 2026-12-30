//! What one visitor may use of the public demo. Off unless `DEMO_MODE` is set.

use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::request::Parts,
};

const MINUTE: Duration = Duration::from_mins(1);
const HOUR: Duration = Duration::from_hours(1);
const DAY: Duration = Duration::from_hours(24);
/// Counters are swept once there are this many.
const MANY: usize = 10_000;

/// Things a visitor can do too much of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Use {
    NewDay,
    Roads,
    Message,
    MessageToday,
}

impl Use {
    /// How many are allowed in how long. An office can share one address, so these
    /// are well above what one person needs.
    fn allowance(self) -> (u32, Duration) {
        match self {
            Self::NewDay => (30, HOUR),
            Self::Roads => (120, MINUTE),
            Self::Message => (6, MINUTE),
            Self::MessageToday => (20, DAY),
        }
    }
}

/// Screens open at once from one address, and altogether.
const SCREENS_EACH: usize = 20;
const SCREENS: usize = 400;

#[derive(Debug, Default)]
struct Counts {
    uses: HashMap<(Use, IpAddr), (Instant, u32)>,
    screens: HashMap<IpAddr, usize>,
}

/// Counts what each address uses. Clones share the counts.
#[derive(Debug, Clone, Default)]
pub struct Limits {
    /// Typed messages a day that may go to a model, for everyone together. `None`
    /// turns every limit off.
    messages_a_day: Option<i32>,
    trust_proxy: bool,
    counts: Arc<Mutex<Counts>>,
}

impl Limits {
    /// For the public demo. With `trust_proxy` the address is the one the proxy saw,
    /// which is only safe when nothing but the proxy can reach the server.
    #[must_use]
    pub fn demo(messages_a_day: i32, trust_proxy: bool) -> Self {
        Self {
            messages_a_day: Some(messages_a_day),
            trust_proxy,
            counts: Arc::default(),
        }
    }

    #[must_use]
    pub fn messages_a_day(&self) -> Option<i32> {
        self.messages_a_day
    }

    /// Count one use. False if this visitor has had their share for now.
    #[must_use]
    pub fn allow(&self, what: Use, visitor: Visitor) -> bool {
        self.allow_at(what, visitor, Instant::now())
    }

    fn allow_at(&self, what: Use, visitor: Visitor, now: Instant) -> bool {
        if self.messages_a_day.is_none() {
            return true;
        }
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        if counts.uses.len() > MANY {
            let current =
                |what: Use, since: Instant| now.duration_since(since) < what.allowance().1;
            counts
                .uses
                .retain(|(what, _), (since, _)| current(*what, *since));
        }
        let (most, window) = what.allowance();
        let (since, used) = counts.uses.entry((what, visitor.0)).or_insert((now, 0));
        if now.duration_since(*since) >= window {
            (*since, *used) = (now, 0);
        }
        *used += 1;
        *used <= most
    }

    /// Room for one more screen, held until it is dropped. `None` if there is none.
    #[must_use]
    pub fn screen(&self, visitor: Visitor) -> Option<Screen> {
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        let all: usize = counts.screens.values().sum();
        let mine = counts.screens.entry(visitor.0).or_default();
        if self.messages_a_day.is_some() && (*mine >= SCREENS_EACH || all >= SCREENS) {
            return None;
        }
        *mine += 1;
        Some(Screen(self.clone(), visitor))
    }

    /// How fast one screen may ask for changes.
    #[must_use]
    pub fn pace(&self) -> Pace {
        Pace {
            left: Pace::BURST,
            filled: Instant::now(),
            free: self.messages_a_day.is_none(),
        }
    }
}

#[derive(Debug)]
pub struct Screen(Limits, Visitor);

impl Drop for Screen {
    fn drop(&mut self) {
        let mut counts = self.0.counts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mine) = counts.screens.get_mut(&self.1.0) {
            *mine -= 1;
            if *mine == 0 {
                counts.screens.remove(&self.1.0);
            }
        }
    }
}

/// A repair is a search, so a script must not ask for them as fast as it can.
#[derive(Debug)]
pub struct Pace {
    left: f64,
    filled: Instant,
    free: bool,
}

impl Pace {
    const BURST: f64 = 10.0;
    const A_SECOND: f64 = 3.0;

    pub fn allow(&mut self) -> bool {
        self.allow_at(Instant::now())
    }

    fn allow_at(&mut self, now: Instant) -> bool {
        let gained = now.duration_since(self.filled).as_secs_f64() * Self::A_SECOND;
        self.left = (self.left + gained).min(Self::BURST);
        self.filled = now;
        if self.free {
            return true;
        }
        let enough = self.left >= 1.0;
        if enough {
            self.left -= 1.0;
        }
        enough
    }
}

/// Who is asking, as far as limits go: an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visitor(IpAddr);

impl Visitor {
    fn new(address: IpAddr) -> Self {
        Self(match address.to_canonical() {
            // One home or phone has a whole block of these to pick from.
            IpAddr::V6(v6) => IpAddr::V6((v6.to_bits() >> 64 << 64).into()),
            v4 @ IpAddr::V4(_) => v4,
        })
    }
}

impl<S> FromRequestParts<S> for Visitor
where
    S: Send + Sync,
    Limits: axum::extract::FromRef<S>,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let limits = <Limits as axum::extract::FromRef<S>>::from_ref(state);
        // The proxy adds the address it saw at the end. Anything before is hearsay.
        let seen = parts.headers.get_all("x-forwarded-for").iter().next_back();
        let seen = seen
            .filter(|_| limits.trust_proxy)
            .and_then(|list| list.to_str().ok()?.rsplit(',').next()?.trim().parse().ok());
        let direct = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        let address = seen.or(direct.map(|ConnectInfo(address)| address.ip()));
        Ok(Self::new(address.unwrap_or(IpAddr::from([0, 0, 0, 0]))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visitor(address: &str) -> Visitor {
        Visitor::new(address.parse().expect("an address"))
    }

    #[test]
    fn each_address_has_a_share_that_comes_back() {
        let limits = Limits::demo(100, false);
        let (ann, bob, now) = (visitor("1.1.1.1"), visitor("2.2.2.2"), Instant::now());

        for _ in 0..6 {
            assert!(limits.allow_at(Use::Message, ann, now));
        }

        assert!(!limits.allow_at(Use::Message, ann, now));
        assert!(limits.allow_at(Use::Message, bob, now));
        assert!(limits.allow_at(Use::NewDay, ann, now));
        assert!(limits.allow_at(Use::Message, ann, now + MINUTE));
    }

    #[test]
    fn nothing_is_limited_outside_the_demo() {
        let limits = Limits::default();
        let ann = visitor("1.1.1.1");
        let mut pace = limits.pace();
        let screens: Vec<_> = (0..500).map(|_| limits.screen(ann)).collect();

        assert!(screens.iter().all(Option::is_some));
        assert!((0..500).all(|_| limits.allow(Use::Message, ann) && pace.allow()));
    }

    #[test]
    fn a_closed_screen_makes_room() {
        let limits = Limits::demo(100, false);
        let ann = visitor("1.1.1.1");
        let mut open: Vec<_> = (0..SCREENS_EACH).map(|_| limits.screen(ann)).collect();
        assert!(open.iter().all(Option::is_some));
        assert!(limits.screen(ann).is_none());
        assert!(limits.screen(visitor("2.2.2.2")).is_some());

        open.pop();

        assert!(limits.screen(ann).is_some());
    }

    #[test]
    fn a_screen_may_hurry_but_not_for_long() {
        let mut pace = Limits::demo(100, false).pace();
        let now = pace.filled;

        assert_eq!((0..50).filter(|_| pace.allow_at(now)).count(), 10);
        let later = now + Duration::from_secs(2);
        assert_eq!((0..50).filter(|_| pace.allow_at(later)).count(), 6);
    }

    #[test]
    fn a_whole_block_of_long_addresses_is_one_visitor() {
        assert_eq!(visitor("2001:db8:1:2::1"), visitor("2001:db8:1:2:ffff::9"));
        assert_ne!(visitor("2001:db8:1:2::1"), visitor("2001:db8:1:3::1"));
        assert_eq!(visitor("::ffff:1.1.1.1"), visitor("1.1.1.1"));
    }
}
