//! Bounded, TTL-based idempotency cache for `Execute` requests.
//!
//! Deduplication is keyed by `(ClientId, RequestId)`, not by connection, so a
//! retry after reconnect with the same client ID still finds the admission and
//! never re-runs the action. Entries are inserted atomically with admission and
//! expire after the configured TTL; the cache is bounded and evicts the oldest
//! entries first. It is in-memory only: a server restart loses it, which is why
//! scripts also receive `STREAMDECK_REQUEST_ID` for self-deduplication.

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

use streamdeck_protocol::{ActionId, ClientId, RequestId, RunId};

/// Key scoping one client's request. The same `RequestId` from two clients is
/// two independent requests.
pub type DedupeKey = (ClientId, RequestId);

/// Cached admission for one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedupeEntry {
    /// Action that was requested.
    pub action_id: ActionId,
    /// Run identifier issued at admission; echoed on duplicates.
    pub run_id: RunId,
}

#[derive(Clone, Debug)]
struct Record {
    inserted_at: Instant,
    entry: DedupeEntry,
}

/// Result of a lookup, including whether the entry had expired.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DedupeLookup {
    /// An unexpired admission exists; the request is a duplicate.
    Hit(DedupeEntry),
    /// No live admission exists; the request may be admitted.
    Miss,
}

/// Bounded TTL cache mapping `(ClientId, RequestId)` to its admission.
#[derive(Debug)]
pub struct DedupeCache {
    ttl: Duration,
    capacity: usize,
    entries: HashMap<DedupeKey, Record>,
    /// Insertion order for oldest-first eviction; stale entries (replaced or
    /// expired) are skipped lazily.
    order: VecDeque<(Instant, DedupeKey)>,
}

impl DedupeCache {
    /// Create a cache with the given entry TTL and maximum entry count.
    ///
    /// A capacity of `0` is treated as `1` so the cache can never grow
    /// unbounded; `ttl` of zero makes every entry expire immediately.
    #[must_use]
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl,
            capacity: capacity.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    /// Configured entry TTL.
    #[must_use]
    pub const fn ttl(&self) -> Duration {
        self.ttl
    }

    /// Configured maximum number of entries.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of live entries (expired entries are pruned first).
    pub fn len(&mut self, now: Instant) -> usize {
        self.prune_expired(now);
        self.entries.len()
    }

    /// Whether the cache currently holds no live entries.
    pub fn is_empty(&mut self, now: Instant) -> bool {
        self.len(now) == 0
    }

    /// Look up an admission, treating expired entries as absent.
    pub fn lookup(&mut self, key: &DedupeKey, now: Instant) -> DedupeLookup {
        let Some(record) = self.entries.get(key) else {
            return DedupeLookup::Miss;
        };
        if now.saturating_duration_since(record.inserted_at) >= self.ttl {
            self.entries.remove(key);
            return DedupeLookup::Miss;
        }
        DedupeLookup::Hit(record.entry.clone())
    }

    /// Insert (or refresh) an admission.
    ///
    /// Inserting an existing key refreshes its TTL and value without growing the
    /// cache. When the cache is full, entries are evicted oldest-first.
    pub fn insert(&mut self, key: DedupeKey, entry: DedupeEntry, now: Instant) {
        self.entries.insert(
            key,
            Record {
                inserted_at: now,
                entry,
            },
        );
        self.order.push_back((now, key));

        while self.entries.len() > self.capacity {
            let Some((inserted_at, oldest_key)) = self.order.pop_front() else {
                break;
            };
            let is_current = self
                .entries
                .get(&oldest_key)
                .is_some_and(|record| record.inserted_at == inserted_at);
            if is_current {
                self.entries.remove(&oldest_key);
            }
        }
    }

    /// Remove all expired entries and stale order markers.
    fn prune_expired(&mut self, now: Instant) {
        self.entries
            .retain(|_, record| now.saturating_duration_since(record.inserted_at) < self.ttl);
        while let Some((inserted_at, key)) = self.order.front() {
            let current = self
                .entries
                .get(key)
                .is_some_and(|record| record.inserted_at == *inserted_at);
            if current {
                break;
            }
            self.order.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::clone_on_copy
    )]
    use super::*;

    fn key(client: &ClientId, request: &RequestId) -> DedupeKey {
        (*client, *request)
    }

    fn entry(action: &str) -> DedupeEntry {
        DedupeEntry {
            action_id: ActionId::new(action).expect("valid action id"),
            run_id: RunId::new(),
        }
    }

    #[test]
    fn miss_then_hit_returns_same_admission() {
        let mut cache = DedupeCache::new(Duration::from_secs(300), 1024);
        let now = Instant::now();
        let client = ClientId::new();
        let request = RequestId::new();
        let k = key(&client, &request);
        assert_eq!(cache.lookup(&k, now), DedupeLookup::Miss);

        let admission = entry("mic.toggle");
        cache.insert(k.clone(), admission.clone(), now);
        assert_eq!(cache.lookup(&k, now), DedupeLookup::Hit(admission));
        assert_eq!(cache.len(now), 1);
    }

    #[test]
    fn dedupe_is_scoped_by_client_id() {
        let mut cache = DedupeCache::new(Duration::from_secs(300), 1024);
        let now = Instant::now();
        let request = RequestId::new();
        let first_client = ClientId::new();
        let second_client = ClientId::new();
        cache.insert(key(&first_client, &request), entry("mic.toggle"), now);
        assert!(matches!(
            cache.lookup(&key(&first_client, &request), now),
            DedupeLookup::Hit(_)
        ));
        assert_eq!(
            cache.lookup(&key(&second_client, &request), now),
            DedupeLookup::Miss
        );
    }

    #[test]
    fn entries_expire_after_ttl() {
        let mut cache = DedupeCache::new(Duration::from_secs(300), 1024);
        let start = Instant::now();
        let client = ClientId::new();
        let request = RequestId::new();
        let k = key(&client, &request);
        cache.insert(k.clone(), entry("mic.toggle"), start);
        let almost = start + Duration::from_millis(299_999);
        assert!(matches!(cache.lookup(&k, almost), DedupeLookup::Hit(_)));
        let expired = start + Duration::from_secs(300);
        assert_eq!(cache.lookup(&k, expired), DedupeLookup::Miss);
        assert_eq!(cache.len(expired), 0);
    }

    #[test]
    fn capacity_is_bounded_and_evicts_oldest() {
        let mut cache = DedupeCache::new(Duration::from_secs(300), 3);
        let now = Instant::now();
        let client = ClientId::new();
        let mut keys = Vec::new();
        for _ in 0..5 {
            let k = key(&client, &RequestId::new());
            cache.insert(k.clone(), entry("volume.up"), now);
            keys.push(k);
        }
        assert_eq!(cache.len(now), 3);
        assert_eq!(cache.lookup(&keys[0], now), DedupeLookup::Miss);
        assert_eq!(cache.lookup(&keys[1], now), DedupeLookup::Miss);
        assert!(matches!(cache.lookup(&keys[2], now), DedupeLookup::Hit(_)));
        assert!(matches!(cache.lookup(&keys[3], now), DedupeLookup::Hit(_)));
        assert!(matches!(cache.lookup(&keys[4], now), DedupeLookup::Hit(_)));
    }

    #[test]
    fn replacing_a_key_refreshes_without_growing() {
        let mut cache = DedupeCache::new(Duration::from_secs(300), 2);
        let start = Instant::now();
        let client = ClientId::new();
        let k = key(&client, &RequestId::new());
        let first = entry("mic.toggle");
        cache.insert(k.clone(), first, start);
        let second = entry("volume.up");
        let later = start + Duration::from_secs(100);
        cache.insert(k.clone(), second.clone(), later);
        assert_eq!(cache.len(later), 1);
        // The refreshed entry expires relative to the second insert.
        let after_first_ttl = start + Duration::from_secs(301);
        assert_eq!(cache.lookup(&k, after_first_ttl), DedupeLookup::Hit(second));
    }

    #[test]
    fn zero_ttl_expires_immediately_and_zero_capacity_is_clamped() {
        let mut cache = DedupeCache::new(Duration::ZERO, 0);
        assert_eq!(cache.capacity(), 1);
        let now = Instant::now();
        let k = key(&ClientId::new(), &RequestId::new());
        cache.insert(k.clone(), entry("mic.toggle"), now);
        assert_eq!(cache.lookup(&k, now), DedupeLookup::Miss);
    }
}
