//! The challenge store: records, attempt counters and the current session challenge, in a cache store
//! shared between processes.
//!
//! Every operation runs in a background context, so it never joins a database transaction the caller has
//! open, and is bounded by a timeout. Failures are errors, never passes.

use std::future::Future;
use std::net::IpAddr;
use std::time::Duration;

use laravel::cache::Repository;
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;

use crate::challenge::{Error, Mode, Record, Verdict};
use crate::verifier::Keys;

/// How long a store operation may take before the check fails closed.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub(crate) struct ChallengeStore {
    name: Option<String>,
    timeout: Duration,
}

/// Milliseconds since the Unix epoch on the framework clock (which tests can move).
pub(crate) fn now_ms() -> i64 {
    laravel::now().timestamp().as_millisecond()
}

fn record_key(id: &str) -> String {
    format!("captcha:c:{id}")
}

fn counter_key(id: &str) -> String {
    format!("captcha:n:{id}")
}

/// The key of a session's current challenge for a profile. The session id is hashed, so it never
/// appears in the store.
fn current_key(session_id: &str, profile: &str) -> String {
    let hash = Sha256::digest(session_id.as_bytes());
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    format!("captcha:s:{hex}:{profile}")
}

/// A unit in a fixed clock-minute window. Return it at most once, even if a store error
/// leaves the outcome of the decrement unknown.
struct Reservation {
    key: String,
    returned: bool,
}

impl Reservation {
    async fn reserve(cache: &Repository, prefix: &str, limit: u32) -> Result<Option<Self>, Error> {
        let minute = now_ms().div_euclid(60_000);
        let mut reservation = Self {
            key: format!("{prefix}:{minute}"),
            returned: false,
        };
        let count = cache
            .increment_or_add(&reservation.key, 1, Duration::from_secs(120))
            .await
            .map_err(Error::Store)?;
        if count > i64::from(limit) {
            reservation.give_back(cache).await?;
            return Ok(None);
        }
        Ok(Some(reservation))
    }

    async fn give_back(&mut self, cache: &Repository) -> Result<(), Error> {
        if std::mem::replace(&mut self.returned, true) {
            return Ok(());
        }
        let count = cache.decrement(&self.key, 1).await.map_err(Error::Store)?;
        if count.is_none() {
            return Err(Error::Store(laravel::abort_with(
                500,
                "the captcha quota counter disappeared",
            )));
        }
        Ok(())
    }
}

impl ChallengeStore {
    pub(crate) fn new(name: Option<String>) -> Self {
        Self { name, timeout: TIMEOUT }
    }

    fn repository(name: Option<&str>) -> laravel::Result<Repository> {
        match name {
            Some(name) => laravel::cache::store(name),
            None => laravel::cache::manager().default_store(),
        }
    }

    /// Runs an operation outside the caller's transaction and signals when the caller can no
    /// longer use the result. The operation can still finish cleanup after that signal.
    async fn background<T, F, Fut>(&self, operation: F) -> Result<T, Error>
    where
        T: Send + 'static,
        F: FnOnce(Repository, oneshot::Receiver<()>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, Error>> + Send + 'static,
    {
        let (sender, receiver) = oneshot::channel();
        let (_cancel, cancelled) = oneshot::channel();
        let name = self.name.clone();
        laravel::task::background(async move {
            let result = match Self::repository(name.as_deref()) {
                Ok(repository) => operation(repository, cancelled).await,
                Err(error) => Err(Error::Store(error)),
            };
            let _ = sender.send(result);
            Ok(())
        })
        .map_err(|error| Error::Background(error.to_string()))?;
        match tokio::time::timeout(self.timeout, receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(Error::Background("the store operation was dropped".into())),
            Err(_) => Err(Error::Timeout(self.timeout)),
        }
    }

    async fn isolated<T, F, Fut>(&self, operation: F) -> Result<T, Error>
    where
        T: Send + 'static,
        F: FnOnce(Repository) -> Fut + Send + 'static,
        Fut: Future<Output = laravel::Result<T>> + Send + 'static,
    {
        self.background(move |cache, cancelled| async move {
            tokio::select! {
                biased;
                _ = cancelled => Err(Self::cancelled()),
                result = operation(cache) => result.map_err(Error::Store),
            }
        })
        .await
    }

    fn cancelled() -> Error {
        Error::Background("the caller stopped waiting for the store".into())
    }

    /// Stores a new challenge: its attempt counter first (for a limited policy), then its record. Both
    /// live until the deadline.
    pub(crate) async fn put(&self, record: Record, ttl: Duration) -> Result<(), Error> {
        self.isolated(move |cache| async move {
            if record.max_attempts.is_some() {
                cache.put(&counter_key(&record.id), 0_i64, ttl).await?;
            }
            cache.put(&record_key(&record.id), &record, ttl).await
        })
        .await
    }

    /// Makes `id` the session's current challenge for `profile`. The last write wins.
    pub(crate) async fn set_current(
        &self,
        session_id: &str,
        profile: &str,
        id: &str,
        ttl: Duration,
    ) -> Result<(), Error> {
        let key = current_key(session_id, profile);
        let id = id.to_owned();
        self.isolated(move |cache| async move { cache.put(&key, id, ttl).await })
            .await
    }

    /// Both image routes share one quota per client across all profiles.
    pub(crate) async fn admit_image(&self, client: IpAddr, limit: u32) -> Result<(), Error> {
        let prefix = format!("captcha:lim:issue:*:{client}");
        self.background(move |cache, cancelled| async move {
            tokio::select! {
                biased;
                _ = cancelled => Err(Self::cancelled()),
                result = Reservation::reserve(&cache, &prefix, limit) => {
                    if result?.is_some() { Ok(()) } else { Err(Error::TooManyImages) }
                }
            }
        })
        .await
    }

    /// Reserves quota before reading either the session pointer or the record.
    pub(crate) async fn consume(
        &self,
        id: &str,
        session_id: Option<&str>,
        profile: &str,
        keys: Keys,
        input: String,
        failure_quota: (IpAddr, u32),
    ) -> Result<Verdict, Error> {
        let current = session_id.map(|session_id| current_key(session_id, profile));
        let id = id.to_owned();
        let profile = profile.to_owned();
        let (client, limit) = failure_quota;
        let prefix = format!("captcha:lim:fail:{profile}:{client}");
        let timeout = self.timeout;
        self.background(move |cache, mut cancelled| async move {
            let admission = tokio::time::timeout(timeout, Reservation::reserve(&cache, &prefix, limit))
                .await
                .map_err(|_| Error::Timeout(timeout))??;
            let Some(mut reservation) = admission else {
                return Ok(Verdict::Throttled);
            };
            let mut may_have_counted = false;
            let result = tokio::select! {
                biased;
                _ = &mut cancelled => Err(Self::cancelled()),
                result = Self::consume_record(&cache, &id, &profile, current.as_deref(), &keys, &input, &mut may_have_counted) => {
                    result.map_err(Error::Store)
                }
            };
            let refund = match &result {
                Ok(verdict) => !matches!(verdict, Verdict::Wrong { .. }),
                Err(_) => !may_have_counted,
            };
            if refund {
                tokio::time::timeout(timeout, reservation.give_back(&cache))
                    .await
                    .map_err(|_| Error::Timeout(timeout))??;
            }
            result
        })
        .await
    }

    async fn consume_record(
        cache: &Repository,
        id: &str,
        profile: &str,
        current: Option<&str>,
        keys: &Keys,
        input: &str,
        may_have_counted: &mut bool,
    ) -> laravel::Result<Verdict> {
        let mode = if let Some(key) = current {
            if cache.get::<String>(key).await?.as_deref() != Some(id) {
                return Ok(Verdict::Missing);
            }
            Mode::Session
        } else {
            Mode::Keyed
        };
        let Some(record) = cache.get::<Record>(&record_key(id)).await? else {
            return Ok(Verdict::Missing);
        };
        if record.id != id || record.mode != mode {
            return Ok(Verdict::Missing);
        }
        if record.profile != profile {
            return Ok(Verdict::ProfileMismatch);
        }
        if now_ms() >= record.deadline_ms {
            return Ok(Verdict::Expired);
        }
        // An interrupted increment can still have reached the store. For an unlimited
        // profile, this is also the point after which comparison can have happened.
        *may_have_counted = true;
        let used = match record.max_attempts {
            Some(max) => match cache.increment(&counter_key(id), 1).await? {
                None => return Ok(Verdict::Missing),
                Some(used) if used > i64::from(max) => return Ok(Verdict::Exhausted),
                Some(used) => Some((max, used)),
            },
            None => None,
        };
        let normalized = crate::verifier::normalize(input, record.sensitive);
        let correct = normalized.as_deref().is_some_and(|input| {
            decode_hex(&record.verifier).is_some_and(|verifier| keys.verify(id, profile, input, &verifier))
        });
        if !correct {
            let remaining = used.map(|(max, used)| u32::try_from(i64::from(max) - used).unwrap_or(0));
            return Ok(Verdict::Wrong { remaining });
        }
        if now_ms() >= record.deadline_ms || !cache.forget(&record_key(id)).await? {
            return Ok(Verdict::Missing);
        }
        if record.max_attempts.is_some() {
            cache.forget(&counter_key(id)).await?;
        }
        // The refresh can have replaced the pointer since the check first read it.
        // Recheck after the atomic claim. The pointer belongs to the issuer and expires by TTL.
        if let Some(key) = current
            && cache.get::<String>(key).await?.as_deref() != Some(id)
        {
            return Ok(Verdict::Missing);
        }
        Ok(if now_ms() < record.deadline_ms {
            Verdict::Passed
        } else {
            Verdict::Missing
        })
    }
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect()
}
