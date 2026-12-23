//! The on-demand state machine with a fake server: start, concurrent joins, timeout, idle
//! stop, a join while stopping.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::{BoxFuture, Exited, OnDemand, Ops, State};
use crate::config::{Action, OnDemand as Settings, ProxyConfig};

/// A server that answers pings once started (after `boot`), unless `broken`.
#[derive(Default)]
struct Fake {
    up: Arc<AtomicBool>,
    broken: AtomicBool,
    starts: AtomicUsize,
    stops: AtomicUsize,
    boot: Duration,
}

impl Ops for Fake {
    fn run(&self, _: &str, _: &Action, start: bool, _: Exited) -> BoxFuture<Result<(), String>> {
        let up = Arc::clone(&self.up);
        if start {
            self.starts.fetch_add(1, Ordering::SeqCst);
            if !self.broken.load(Ordering::SeqCst) {
                let boot = self.boot;
                tokio::spawn(async move {
                    tokio::time::sleep(boot).await;
                    up.store(true, Ordering::SeqCst);
                });
            }
        } else {
            self.stops.fetch_add(1, Ordering::SeqCst);
            up.store(false, Ordering::SeqCst);
        }
        Box::pin(std::future::ready(Ok(())))
    }

    fn console(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn alive(&self, _: &str) -> BoxFuture<bool> {
        Box::pin(std::future::ready(self.up.load(Ordering::SeqCst)))
    }
}

fn settings() -> Arc<Settings> {
    let command = Action::Command {
        command: "true".to_owned(),
        dir: None,
        output: None,
        env: Vec::new(),
    };
    Arc::new(Settings {
        start: command.clone(),
        stop: Some(command),
        stop_after_idle: Duration::from_secs(60),
        start_timeout: Duration::from_secs(1),
        stop_timeout: Duration::from_secs(1),
        starting_message: String::new(),
        offline_motd: String::new(),
    })
}

fn setup(boot: Duration) -> (Arc<Fake>, Arc<OnDemand>, ProxyConfig) {
    let fake = Arc::new(Fake {
        boot,
        ..Fake::default()
    });
    let ops: Arc<dyn Ops> = fake.clone();
    let on_demand = Arc::new(OnDemand::new(ops));
    let mut config = ProxyConfig::default();
    config
        .servers
        .insert("s".to_owned(), "127.0.0.1:1".to_owned());
    config.on_demand.insert("s".to_owned(), settings());
    (fake, on_demand, config)
}

fn lookup(config: &ProxyConfig) -> impl Fn(&str) -> Option<(Arc<Settings>, String)> + '_ {
    |name| {
        Some((
            Arc::clone(config.on_demand.get(name)?),
            config.servers.get(name)?.clone(),
        ))
    }
}

async fn reach(on_demand: &OnDemand, state: State) {
    let started = Instant::now();
    while on_demand.state("s") != state {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "never {state:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn concurrent_joins_start_once() {
    let (fake, on_demand, _) = setup(Duration::from_millis(300));
    let s = settings();
    let joins: Vec<_> = (0..10)
        .map(|_| {
            let (o, s) = (Arc::clone(&on_demand), Arc::clone(&s));
            tokio::spawn(async move { o.ensure("s", "127.0.0.1:1", &s).await })
        })
        .collect();
    for join in joins {
        assert_eq!(join.await.unwrap(), Ok(false));
    }
    assert_eq!(fake.starts.load(Ordering::SeqCst), 1);
    assert_eq!(on_demand.state("s"), State::Running);
    // Running: no second start, and the caller knows it was running.
    assert_eq!(on_demand.ensure("s", "127.0.0.1:1", &s).await, Ok(true));
    assert_eq!(fake.starts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn running_server_is_not_started() {
    let (fake, on_demand, _) = setup(Duration::ZERO);
    fake.up.store(true, Ordering::SeqCst);
    assert!(
        on_demand
            .ensure("s", "127.0.0.1:1", &settings())
            .await
            .is_ok()
    );
    assert_eq!(fake.starts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn start_timeout_fails_and_next_join_tries_again() {
    let (fake, on_demand, _) = setup(Duration::ZERO);
    fake.broken.store(true, Ordering::SeqCst);
    let s = settings();
    let error = on_demand.ensure("s", "127.0.0.1:1", &s).await.unwrap_err();
    assert!(error.contains("did not answer within 1 s"), "{error}");
    assert_eq!(on_demand.state("s"), State::Stopped);
    fake.broken.store(false, Ordering::SeqCst);
    // Not at once after a failure: the next start waits.
    let error = on_demand.ensure("s", "127.0.0.1:1", &s).await.unwrap_err();
    assert!(error.contains("next try is possible in 5 s"), "{error}");
    assert_eq!(fake.starts.load(Ordering::SeqCst), 1);
    on_demand.server("s").inner().retry_at = None;
    assert_eq!(on_demand.ensure("s", "127.0.0.1:1", &s).await, Ok(false));
    assert_eq!(fake.starts.load(Ordering::SeqCst), 2);
    assert_eq!(on_demand.server("s").inner().failures, 0);
}

#[tokio::test]
async fn idle_server_stops_and_restarts_on_join() {
    let (fake, on_demand, config) = setup(Duration::from_millis(50));
    let s = settings();
    on_demand.ensure("s", "127.0.0.1:1", &s).await.unwrap();
    let later = Instant::now() + Duration::from_secs(61);
    // Players on it: it keeps running, and the idle time starts again.
    on_demand.tick(later, lookup(&config), |_| 1);
    on_demand.tick(later + Duration::from_secs(30), lookup(&config), |_| 0);
    assert_eq!(on_demand.state("s"), State::Running);
    on_demand.tick(later + Duration::from_secs(61), lookup(&config), |_| 0);
    assert_eq!(on_demand.state("s"), State::Stopping);
    // A join while it stops waits for the stop, then starts it again.
    assert_eq!(on_demand.ensure("s", "127.0.0.1:1", &s).await, Ok(false));
    assert_eq!(fake.stops.load(Ordering::SeqCst), 1);
    assert_eq!(fake.starts.load(Ordering::SeqCst), 2);
    assert_eq!(on_demand.state("s"), State::Running);
}

#[tokio::test]
async fn lost_and_observed_servers() {
    let (fake, on_demand, config) = setup(Duration::ZERO);
    on_demand.observe("s", false);
    assert_eq!(on_demand.state("s"), State::Stopped);
    on_demand
        .ensure("s", "127.0.0.1:1", &settings())
        .await
        .unwrap();
    on_demand.lost("s");
    assert_eq!(on_demand.state("s"), State::Unknown);
    // Without stop-after-idle nothing is stopped.
    let mut config = config;
    let mut s = (*settings()).clone();
    s.stop_after_idle = Duration::ZERO;
    config.on_demand.insert("s".to_owned(), Arc::new(s));
    on_demand.observe("s", true);
    on_demand.tick(
        Instant::now() + Duration::from_secs(3600),
        lookup(&config),
        |_| 0,
    );
    reach(&on_demand, State::Running).await;
    assert_eq!(fake.stops.load(Ordering::SeqCst), 0);
}

/// A server that must not start is not started, whoever waits for it; one that runs stays
/// reachable.
#[tokio::test]
async fn a_barred_server_does_not_start() {
    let (fake, on_demand, _) = setup(Duration::ZERO);
    let s = settings();
    on_demand.allow_start("s", false);
    assert!(on_demand.ensure("s", "127.0.0.1:1", &s).await.is_err());
    assert_eq!(fake.starts.load(Ordering::SeqCst), 0);
    on_demand.allow_start("s", true);
    assert_eq!(on_demand.ensure("s", "127.0.0.1:1", &s).await, Ok(false));
    on_demand.allow_start("s", false);
    assert_eq!(on_demand.ensure("s", "127.0.0.1:1", &s).await, Ok(true));
}
