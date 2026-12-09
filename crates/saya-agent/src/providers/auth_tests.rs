use super::auth::{
    AccessToken, AuthRejection, MAX_TOKEN_BYTES, MAX_TOKEN_LIFETIME, RequestAuth, Secret,
    TOKEN_FETCH_TIMEOUT, TOKEN_SKEW, TokenCache, TokenSource,
};
use crate::{ControlledProviderError, ProviderError};
use async_trait::async_trait;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

const SECRET: &str = "sekrit-value-0042";

/// A source that hands out `tok-0`, `tok-1`, ... and counts its fetches.
struct Counting {
    fetches: AtomicUsize,
    lifetime: Duration,
    delay: Duration,
}

impl Counting {
    fn new(lifetime_secs: u64) -> Arc<Self> {
        Arc::new(Self {
            fetches: AtomicUsize::new(0),
            lifetime: Duration::from_secs(lifetime_secs),
            delay: Duration::ZERO,
        })
    }

    fn fetched(&self) -> usize {
        self.fetches.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl TokenSource for Counting {
    async fn fetch(&self) -> Result<AccessToken, ProviderError> {
        tokio::time::sleep(self.delay).await;
        let n = self.fetches.fetch_add(1, Ordering::SeqCst);
        AccessToken::new(format!("tok-{n}"), self.lifetime)
    }
}

async fn text(cache: &TokenCache) -> String {
    cache.get().await.unwrap().expose().to_owned()
}

fn unauthorized() -> ProviderError {
    ProviderError::Request("HTTP 401: authentication failed".into())
}

#[tokio::test(start_paused = true)]
async fn a_token_is_reused_until_its_expiry_minus_the_skew() {
    let source = Counting::new(3600);
    let cache = TokenCache::new(source.clone());
    assert_eq!(text(&cache).await, "tok-0");
    tokio::time::advance(Duration::from_secs(3600) - TOKEN_SKEW - Duration::from_secs(1)).await;
    assert_eq!(text(&cache).await, "tok-0");
    assert_eq!(source.fetched(), 1);
    tokio::time::advance(Duration::from_secs(2)).await;
    assert_eq!(text(&cache).await, "tok-1");
    assert_eq!(source.fetched(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_token_that_expires_within_the_skew_is_never_reused() {
    let source = Counting::new(30);
    let cache = TokenCache::new(source.clone());
    text(&cache).await;
    text(&cache).await;
    assert_eq!(source.fetched(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_claimed_lifetime_beyond_a_day_is_clamped() {
    let source = Counting::new(u64::MAX / 4);
    let cache = TokenCache::new(source.clone());
    text(&cache).await;
    tokio::time::advance(MAX_TOKEN_LIFETIME - TOKEN_SKEW - Duration::from_secs(1)).await;
    text(&cache).await;
    assert_eq!(source.fetched(), 1);
    tokio::time::advance(Duration::from_secs(2)).await;
    text(&cache).await;
    assert_eq!(source.fetched(), 2);
}

#[tokio::test(start_paused = true)]
async fn concurrent_callers_share_one_fetch() {
    let source = Arc::new(Counting {
        fetches: AtomicUsize::new(0),
        lifetime: Duration::from_secs(3600),
        delay: Duration::from_secs(1),
    });
    let cache = Arc::new(TokenCache::new(source.clone()));
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let cache = cache.clone();
            tokio::spawn(async move { text(&cache).await })
        })
        .collect();
    for task in tasks {
        assert_eq!(task.await.unwrap(), "tok-0");
    }
    assert_eq!(source.fetched(), 1);
}

struct Hangs;

#[async_trait]
impl TokenSource for Hangs {
    async fn fetch(&self) -> Result<AccessToken, ProviderError> {
        std::future::pending().await
    }
}

#[tokio::test(start_paused = true)]
async fn a_source_that_never_answers_is_cut_by_the_fetch_deadline() {
    let cache = TokenCache::new(Arc::new(Hangs));
    let started = tokio::time::Instant::now();
    let error = cache.get().await.unwrap_err();
    assert!(matches!(error, ProviderError::Unavailable(_)), "{error:?}");
    assert_eq!(started.elapsed(), TOKEN_FETCH_TIMEOUT);
}

#[test]
fn an_access_token_is_bounded() {
    let hour = Duration::from_secs(3600);
    assert!(AccessToken::new("", hour).is_err());
    assert!(AccessToken::new("a\nb", hour).is_err());
    assert!(AccessToken::new("abc", Duration::ZERO).is_err());
    assert!(AccessToken::new("a".repeat(MAX_TOKEN_BYTES + 1), hour).is_err());
    assert!(AccessToken::new("a".repeat(MAX_TOKEN_BYTES), hour).is_ok());
}

/// The retry shape a provider uses: one send, and at most one more after a
/// refresh. `fail` says whether call `n` is rejected.
async fn send_with_one_refresh(
    auth: &RequestAuth,
    calls: &AtomicUsize,
    fail: impl Fn(usize) -> Option<ProviderError>,
) -> Result<usize, ProviderError> {
    let attempt = || {
        let call = calls.fetch_add(1, Ordering::SeqCst);
        fail(call).map_or(Ok(call), Err)
    };
    let ready = auth.ready().await?;
    let Err(error) = attempt() else {
        return Ok(calls.load(Ordering::SeqCst) - 1);
    };
    match auth.refreshed_after(&ready, &error).await? {
        Some(fresh) => {
            assert!(format!("{fresh:?}").contains("<redacted>"));
            attempt()
        }
        None => Err(error),
    }
}

#[tokio::test(start_paused = true)]
async fn a_rejection_refreshes_the_token_once_and_retries_once() {
    let source = Counting::new(3600);
    let auth = RequestAuth::token(source.clone());
    let calls = AtomicUsize::new(0);
    let result = send_with_one_refresh(&auth, &calls, |call| (call == 0).then(unauthorized)).await;
    assert_eq!(result.unwrap(), 1);
    assert_eq!(
        source.fetched(),
        2,
        "the retry used a freshly fetched token"
    );
}

#[tokio::test(start_paused = true)]
async fn a_second_rejection_is_returned_not_retried_again() {
    let source = Counting::new(3600);
    let auth = RequestAuth::token(source.clone());
    let calls = AtomicUsize::new(0);
    let result = send_with_one_refresh(&auth, &calls, |_| Some(unauthorized())).await;
    assert!(result.unwrap_err().is_auth_rejection());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(source.fetched(), 2);
}

#[tokio::test(start_paused = true)]
async fn other_failures_and_static_credentials_are_not_retried() {
    let calls = AtomicUsize::new(0);
    let auth = RequestAuth::token(Counting::new(3600));
    let other = |_| Some(ProviderError::Request("HTTP 400: request rejected".into()));
    let _ = send_with_one_refresh(&auth, &calls, other).await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    for fixed in [
        RequestAuth::bearer(SECRET),
        RequestAuth::header("api-key", SECRET),
    ] {
        calls.store(0, Ordering::SeqCst);
        let result = send_with_one_refresh(&fixed, &calls, |_| Some(unauthorized())).await;
        assert!(result.unwrap_err().is_auth_rejection());
        assert_eq!(calls.load(Ordering::SeqCst), 1, "{fixed:?} cannot refresh");
    }
}

#[tokio::test(start_paused = true)]
async fn a_stale_rejection_does_not_drop_a_token_another_request_refreshed() {
    let source = Counting::new(3600);
    let cache = TokenCache::new(source.clone());
    let stale = cache.get().await.unwrap();
    assert!(cache.invalidate_if(&stale).await);
    assert_eq!(text(&cache).await, "tok-1");
    assert!(!cache.invalidate_if(&stale).await);
    assert_eq!(text(&cache).await, "tok-1");
    assert_eq!(source.fetched(), 2);
}

#[tokio::test]
async fn ready_auth_is_applied_as_the_wire_header_and_marked_sensitive() {
    let client = reqwest::Client::new();
    let bearer = RequestAuth::bearer(SECRET).ready().await.unwrap();
    let request = bearer
        .apply(client.post("http://localhost/"))
        .build()
        .unwrap();
    let value = &request.headers()["authorization"];
    assert_eq!(value, format!("Bearer {SECRET}").as_str());
    assert!(value.is_sensitive());
    let keyed = RequestAuth::header("api-key", SECRET)
        .ready()
        .await
        .unwrap();
    let request = keyed
        .apply(client.post("http://localhost/"))
        .build()
        .unwrap();
    assert_eq!(&request.headers()["api-key"], SECRET);
    assert!(request.headers()["api-key"].is_sensitive());
    assert!(!request.headers().contains_key("authorization"));
}

#[tokio::test]
async fn no_secret_reaches_debug_or_error_text() {
    let source = Counting::new(3600);
    let auth = [
        RequestAuth::bearer(SECRET),
        RequestAuth::header("api-key", SECRET),
        RequestAuth::token(source),
    ];
    for auth in &auth {
        let ready = auth.ready().await.unwrap();
        for text in [format!("{auth:?}"), format!("{ready:?}")] {
            assert!(!text.contains(SECRET) && !text.contains("tok-0"), "{text}");
        }
    }
    let bad = format!("{SECRET}\nbad");
    for error in [
        RequestAuth::bearer(bad.clone()).ready().await.unwrap_err(),
        AccessToken::new(bad.clone(), Duration::from_secs(1)).unwrap_err(),
    ] {
        for text in [format!("{error}"), format!("{error:?}")] {
            assert!(!text.contains(SECRET), "{text}");
        }
    }
    let token = AccessToken::new(SECRET, Duration::from_secs(1)).unwrap();
    assert!(!format!("{token:?}{:?}", Secret::new(SECRET)).contains(SECRET));
}

#[test]
fn only_a_401_is_an_authentication_rejection() {
    assert!(unauthorized().is_auth_rejection());
    assert!(ControlledProviderError::from(unauthorized()).is_auth_rejection());
    for other in [
        "HTTP 403: authentication failed",
        "HTTP 400: request rejected",
        "HTTP 404: endpoint or model not found",
    ] {
        assert!(!ProviderError::Request(other.into()).is_auth_rejection());
    }
    assert!(!ProviderError::Unavailable("HTTP 401".into()).is_auth_rejection());
    assert!(!ControlledProviderError::AdmissionDenied.is_auth_rejection());
}
