//! Worlds: creation from the template, invites, ports handed out up to `max-running` and given
//! back after the stop, deletion after `delete-after-days`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hybrid_protocol::types::Uuid;

use super::{Me, Outcome, Worlds, server_name};
use crate::config::{ProxyConfig, Worlds as Settings};

/// Two adjacent ports nothing listens on, chosen once per test process: a fixed range can be
/// taken by another process on the machine (it lies in the ephemeral range).
fn free_ports() -> (u16, u16) {
    static PORTS: std::sync::OnceLock<(u16, u16)> = std::sync::OnceLock::new();
    *PORTS.get_or_init(|| {
        loop {
            let any = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let first = any.local_addr().unwrap().port();
            if let Some(second) = first.checked_add(1)
                && std::net::TcpListener::bind(("127.0.0.1", second)).is_ok()
            {
                return (first, second);
            }
        }
    })
}

fn settings(dir: &std::path::Path) -> Settings {
    let (first, second) = free_ports();
    let text = format!(
        "enabled = true\nmax-changes-per-hour = 5\nports = \"{first}-{second}\"\nmax-running = 5\n\
         delete-after-days = 1\ntemplate = \"template\"\n\
         [worlds.on-demand]\nstart = {{ command = \"./run\", output = \"log.txt\" }}\n\
         stop = {{ input = \"stop\" }}\n"
    );
    let config = ProxyConfig::parse(&format!("try = []\n[worlds]\n{text}")).unwrap();
    std::fs::create_dir_all(dir.join("template")).unwrap();
    std::fs::write(dir.join("template/server.properties"), "x=1\n").unwrap();
    config.worlds
}

fn me(id: u128, name: &str) -> Me<'_> {
    Me {
        id: Uuid(id),
        name,
        server: None,
        admin: false,
    }
}

#[tokio::test]
async fn create_invite_ports_and_retention() {
    let dir = std::env::temp_dir().join(format!("hybrid-worlds-t-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let worlds = Arc::new(Worlds::open(&settings(&dir), &dir).unwrap());
    // Three worlds, but only two ports.
    for (id, name) in [(1, "One"), (2, "Two"), (3, "Three")] {
        assert!(matches!(worlds.home(me(id, name)), Outcome::Go(..)));
    }
    // The folder is made by the first connection, from the template.
    assert!(!dir.join("worlds").join(Uuid(1).simple()).exists());
    Arc::clone(&worlds).prepare(Uuid(1)).await.unwrap();
    assert!(!worlds.lock().making.contains_key(&Uuid(1)));
    assert!(
        dir.join("worlds")
            .join(Uuid(1).simple())
            .join("server.properties")
            .is_file()
    );
    let a = worlds.target(&server_name(Uuid(1))).unwrap().unwrap();
    let b = worlds.target(&server_name(Uuid(2))).unwrap().unwrap();
    assert_ne!(a.address, b.address);
    assert!(worlds.target(&server_name(Uuid(3))).unwrap().is_err());
    assert!(worlds.target("world-nobody").is_none());
    // Invites: by name, then bound to the UUID that used it.
    let shared_less =
        |w: &Worlds, who: Me<'_>, owner: &str| matches!(w.join(who, owner), Outcome::Go(..));
    assert!(!shared_less(&worlds, me(4, "Friend"), "one"));
    {
        let mut state = worlds.lock();
        let first = state.worlds.first_mut().unwrap();
        first.invited.push(super::store::Friend {
            name: "Friend".to_owned(),
            uuid: None,
        });
    }
    assert!(shared_less(&worlds, me(4, "Friend"), "one"));
    assert!(!shared_less(&worlds, me(5, "friend"), "one"));
    // Stopped worlds give their port back after the grace time; unused ones are deleted.
    let on_demand = crate::ondemand::OnDemand::new(Arc::new(crate::ondemand::System::default()));
    on_demand.observe(&server_name(Uuid(1)), false);
    on_demand.observe(&server_name(Uuid(2)), false);
    let later = Instant::now() + Duration::from_secs(120);
    worlds.tick(&on_demand, &HashMap::new(), later);
    assert!(worlds.target(&server_name(Uuid(3))).unwrap().is_ok());
    {
        let mut state = worlds.lock();
        for w in state.worlds.iter_mut().filter(|w| w.owner != Uuid(3)) {
            w.last_used = 0;
        }
        state.last_retention = None;
    }
    worlds.tick(
        &on_demand,
        &HashMap::new(),
        later + Duration::from_secs(120),
    );
    let left: Vec<Uuid> = worlds.lock().worlds.iter().map(|w| w.owner).collect();
    assert_eq!(left, [Uuid(3)]);
    // The folders are deleted and `worlds.json` written on blocking threads: wait for both.
    for _ in 0..500 {
        if worlds.lock().deleting.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(worlds.lock().deleting.is_empty());
    worlds.flush();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn limit_and_warnings() {
    use super::limit::{HOUR, Notice, record, wait};
    let mut times = Vec::new();
    let notes: Vec<Option<Notice>> = (0..5).map(|i| record(&mut times, 5, 100 + i)).collect();
    assert_eq!(
        notes,
        [
            None,
            None,
            Some(Notice::Left(2)),
            Some(Notice::Left(1)),
            Some(Notice::Wait(60))
        ]
    );
    // The sixth waits until the first is an hour old.
    assert_eq!(wait(&mut times, 5, 100 + 30 * 60), Some(30));
    assert_eq!(wait(&mut times, 5, 100 + HOUR - 1), Some(1));
    assert_eq!(wait(&mut times, 5, 100 + HOUR), None);
    // Off: nothing is counted.
    let mut off = Vec::new();
    assert_eq!(record(&mut off, 0, 1), None);
    assert_eq!(off, Vec::<u64>::new());
    assert_eq!(wait(&mut vec![1, 2, 3], 0, 4), None);
    // A limit below three warns at its last change.
    assert_eq!(record(&mut Vec::new(), 1, 1), Some(Notice::Wait(60)));
}

#[tokio::test]
async fn delete_confirmation_and_limit() {
    let dir = std::env::temp_dir().join(format!("hybrid-worlds-d-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let worlds = Arc::new(Worlds::open(&settings(&dir), &dir).unwrap());
    let owner = me(1, "One");
    let now = Instant::now();
    assert!(matches!(worlds.ask_delete(owner, now), Outcome::Reply(_)));
    assert!(
        worlds.lock().confirm.is_empty(),
        "no world, nothing to confirm"
    );
    assert!(matches!(worlds.home(owner), Outcome::Go(_, None)));
    // Without asking, and after the confirmation expired, nothing is deleted.
    assert!(worlds.begin_delete(owner, now).is_err());
    worlds.ask_delete(owner, now);
    let late = now + super::delete::CONFIRM_FOR + Duration::from_secs(1);
    assert!(worlds.begin_delete(owner, late).is_err());
    assert!(worlds.lock().deleting.is_empty());
    // Confirmed in time: the world is blocked while it is deleted; the second change.
    worlds.ask_delete(owner, now);
    assert!(matches!(
        worlds.begin_delete(owner, now + Duration::from_secs(29)),
        Ok(None)
    ));
    assert!(worlds.lock().deleting.contains(&Uuid(1)));
    assert!(worlds.target(&server_name(Uuid(1))).unwrap().is_err());
    assert!(matches!(worlds.home(owner), Outcome::Reply(_)));
    // Done: re-creating counts as the third change and warns.
    {
        let mut state = worlds.lock();
        state.deleting.clear();
        state.worlds.clear();
    }
    assert!(matches!(worlds.home(owner), Outcome::Go(_, Some(_))));
    // Five changes, then the limit refuses and survives a restart.
    {
        let mut state = worlds.lock();
        let secs = super::now_secs();
        state
            .changes
            .get_mut(&Uuid(1))
            .unwrap()
            .extend([secs, secs]);
    }
    worlds.flush();
    let reopened = Worlds::open(&settings(&dir), &dir).unwrap();
    assert!(matches!(reopened.ask_delete(owner, now), Outcome::Reply(_)));
    assert!(
        reopened.lock().confirm.is_empty(),
        "the limit refuses first"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A world deleted while its first connection makes its folder: the deletion waits for the
/// folder, and the connection does not go on to start a server.
#[tokio::test]
async fn deleting_a_world_that_is_being_made() {
    let dir = std::env::temp_dir().join(format!("hybrid-worlds-m-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let worlds = Arc::new(Worlds::open(&settings(&dir), &dir).unwrap());
    let folder = dir.join("worlds").join(Uuid(1).simple());
    let now = Instant::now();
    // The folder is made first: the connection is refused all the same.
    worlds.home(me(1, "One"));
    let mut connection = std::pin::pin!(Arc::clone(&worlds).prepare(Uuid(1)));
    assert!(futures_poll(connection.as_mut()).await.is_none());
    worlds.ask_delete(me(1, "One"), now);
    assert!(worlds.begin_delete(me(1, "One"), now).is_ok());
    let ((), made) = tokio::join!(worlds.settle_folder(Uuid(1)), connection);
    assert!(made.is_err());
    assert!(folder.exists(), "the deletion finds the whole folder");
    // The deletion comes first: nobody makes the folder any more.
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(Arc::clone(&worlds).prepare(Uuid(1)).await.is_err());
    {
        let mut state = worlds.lock();
        state.deleting.clear();
        state.worlds.clear();
        state.making.clear();
    }
    assert!(Arc::clone(&worlds).prepare(Uuid(1)).await.is_err());
    assert!(!folder.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Polls `future` once.
async fn futures_poll<F: Future + Unpin>(mut future: F) -> Option<F::Output> {
    std::future::poll_fn(|cx| {
        std::task::Poll::Ready(match std::pin::Pin::new(&mut future).poll(cx) {
            std::task::Poll::Ready(out) => Some(out),
            std::task::Poll::Pending => None,
        })
    })
    .await
}

#[test]
fn old_name_invites_are_bound_on_load() {
    use super::store::{Friend, World, bind_names, known_id};
    let world = |owner: u128, name: &str, invited: Vec<Friend>| World {
        owner: Uuid(owner),
        owner_name: name.to_owned(),
        created: 0,
        last_used: 0,
        difficulty: String::new(),
        port: None,
        invited,
    };
    let by_name = |name: &str| Friend {
        name: name.to_owned(),
        uuid: None,
    };
    let mut worlds = vec![
        world(
            1,
            "One",
            vec![by_name("two"), by_name("Nobody"), by_name("Twice")],
        ),
        world(2, "Two", Vec::new()),
        world(3, "Twice", Vec::new()),
        world(4, "twice", Vec::new()),
    ];
    assert_eq!(known_id(&worlds, "TWO"), Some(Uuid(2)));
    assert_eq!(known_id(&worlds, "twice"), None, "two players had the name");
    assert_eq!(bind_names(&mut worlds), 1);
    let invited = &worlds.first().unwrap().invited;
    assert_eq!(invited.first().unwrap().uuid, Some(Uuid(2)));
    assert!(invited.iter().skip(1).all(|f| f.uuid.is_none()));
}
