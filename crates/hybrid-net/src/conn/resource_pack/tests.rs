use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use hybrid_protocol::client::{ClientError, TestClient};
use hybrid_protocol::packets::common::{ClientInfo, ResourcePackAction as Action};
use hybrid_protocol::packets::configuration::{clientbound::UpdateTags, serverbound as csb};
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::sets::{ClientboundConfiguration, ServerboundPlay};

use super::*;
use crate::{Arrivals, ConfigurationData, ConfigureHook, ConfigureRequest, NetConfig, Network};

fn pack(id: u128, url: &str, required: bool) -> ResourcePackInfo {
    ResourcePackInfo {
        id: Uuid(id),
        url: url.to_owned(),
        hash: String::new(),
        required,
        prompt: None,
    }
}

#[test]
fn packs_are_sent_once_in_order() {
    let ids = |packs: Vec<(ResourcePackInfo, bool)>| -> Vec<_> {
        packs
            .into_iter()
            .map(|(p, offered)| (p.id.0, p.required, offered))
            .collect()
    };
    let own = || Some(pack(1, "own", true));
    let offers = || {
        vec![
            pack(2, "a", false),
            pack(3, "own", false),
            pack(2, "b", false),
        ]
    };
    // The server's pack goes out under the plugin's id and stays required; the second offer
    // with id 2 replaces the first.
    assert_eq!(
        ids(merge(own(), offers(), false)),
        [(3, true, true), (2, false, true)]
    );
    assert_eq!(ids(merge(own(), offers(), true)), [(2, false, true)]);
    assert_eq!(ids(merge(own(), Vec::new(), true)), [(1, true, false)]);
    assert_eq!(ids(merge(None, Vec::new(), true)), []);
}

/// Offers its packs at once; without any it never answers.
#[derive(Debug, Default)]
struct Plugins {
    packs: Vec<ResourcePackInfo>,
    asked: Mutex<Vec<ConfigureRequest>>,
}

impl ConfigureHook for Plugins {
    fn wants(&self) -> bool {
        true
    }

    fn ask(&self, mut request: ConfigureRequest) {
        if !self.packs.is_empty() {
            let (closed, _) = oneshot::channel();
            let answer = std::mem::replace(&mut request.answer, closed);
            answer.send(self.packs.clone()).expect("the client waits");
        }
        self.asked.lock().expect("asked").push(request);
    }
}

fn start(plugins: &Arc<Plugins>) -> (Network, Arrivals) {
    let config = NetConfig {
        bind: ([127, 0, 0, 1], 0).into(),
        online_mode: false,
        configuration_timeout: Duration::from_secs(1),
        resource_pack: Some(pack(1, "https://example.com/own.zip", false)),
        configure_hook: Some(Arc::<Plugins>::clone(plugins)),
        ..NetConfig::default()
    };
    let tags = UpdateTags {
        registries: Vec::new(),
    };
    let configuration = ConfigurationData::new(Vec::new(), Vec::new(), &[], &[], &tags);
    Network::start(config, &crate::StatusInfo::default(), configuration, None).expect("start")
}

/// A client joins and answers pack `id` with `answers(id)`: the packs it was sent and how its
/// configuration ended.
fn join(
    (network, arrivals): &(Network, Arrivals),
    answers: impl Fn(u128) -> Vec<Action>,
) -> (Vec<u128>, std::result::Result<(), String>) {
    let addr = network.local_addr();
    let stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let mut client = TestClient::new(stream);
    client
        .handshake(
            "play.example.org.?_o=example.org%3A25565",
            25565,
            Intent::Login,
        )
        .expect("handshake");
    std::thread::scope(|scope| {
        let login = scope.spawn(|| client.login("Alice", None));
        arrivals.logins.recv().expect("login").admit(false);
        login.join().expect("thread").expect("login");
    });
    let info = ClientInfo {
        language: "de_de".to_owned(),
        ..ClientInfo::default()
    };
    client.send(&csb::ClientInformation(info)).expect("send");
    let mut sent = Vec::new();
    loop {
        let body = match client.recv_raw() {
            Ok(body) => body,
            Err(ClientError::Disconnected(reason)) => return (sent, Err(reason)),
            Err(e) => panic!("{e}"),
        };
        match ClientboundConfiguration::decode(&body).expect("packet") {
            ClientboundConfiguration::SelectKnownPacks(p) => {
                client
                    .send(&csb::SelectKnownPacks { packs: p.packs })
                    .expect("send");
            }
            ClientboundConfiguration::ResourcePackPush(p) => {
                sent.push(p.id.0);
                for action in answers(p.id.0) {
                    client
                        .send(&csb::ResourcePack { id: p.id, action })
                        .expect("send");
                }
            }
            ClientboundConfiguration::Disconnect(d) => return (sent, Err(d.reason.plain())),
            ClientboundConfiguration::FinishConfiguration(_) => {
                client.send(&csb::FinishConfiguration).expect("send");
                return (sent, Ok(()));
            }
            _ => {}
        }
    }
}

/// The pack answers the world gets of the player who joined.
fn reported(arrivals: &Arrivals, count: usize) -> Vec<(u128, Action)> {
    let joined = arrivals.joins.recv().expect("joined");
    let mut got = Vec::new();
    let start = std::time::Instant::now();
    while got.len() < count && start.elapsed() < Duration::from_secs(5) {
        match joined.inbound.try_recv() {
            Ok(inbound) => {
                if let ServerboundPlay::ResourcePack(p) = inbound.packet {
                    got.push((p.id.0, p.action));
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    got
}

#[test]
fn plugins_offer_packs_before_the_player_joins() {
    let loads = |_| vec![Action::Accepted, Action::SuccessfullyLoaded];
    let plugins = Arc::new(Plugins {
        packs: vec![pack(2, "https://example.com/hud.zip", true)],
        ..Plugins::default()
    });
    let net = start(&plugins);
    // The server's pack first, then the plugin's; only the plugin's answers are reported.
    assert_eq!(join(&net, loads), (vec![1, 2], Ok(())));
    assert_eq!(
        reported(&net.1, 2),
        [(2, Action::Accepted), (2, Action::SuccessfullyLoaded)]
    );
    {
        let asked = plugins.asked.lock().expect("asked");
        let request = asked.first().expect("asked");
        assert_eq!(
            (request.name.as_str(), request.host.as_str()),
            ("Alice", "play.example.org:25565")
        );
        assert_eq!(
            (request.locale.as_str(), request.protocol),
            ("de_de", hybrid_protocol::PROTOCOL_VERSION)
        );
    }
    // Declining the plugin's required pack disconnects, as does no answer in time.
    let declines = |id| match id {
        1 => loads(id),
        _ => vec![Action::Declined],
    };
    let (_, end) = join(&net, declines);
    assert_eq!(
        end,
        Err("multiplayer.requiredTexturePrompt.disconnect".to_owned())
    );
    let silent = |id| if id == 1 { loads(id) } else { Vec::new() };
    assert_eq!(join(&net, silent).1, Err("disconnect.timeout".to_owned()));
    net.0.shutdown();

    // A client that never answers for an optional pack joins once the time is over.
    let net = start(&Arc::new(Plugins {
        packs: vec![pack(2, "https://example.com/hud.zip", false)],
        ..Plugins::default()
    }));
    assert_eq!(join(&net, silent), (vec![1, 2], Ok(())));
    net.0.shutdown();

    // Plugins that take too long: the player joins without their packs.
    let plugins = Arc::new(Plugins::default());
    let net = start(&plugins);
    assert_eq!(join(&net, loads), (vec![1], Ok(())));
    let asked = plugins.asked.lock().expect("asked");
    assert!(asked.first().expect("asked").answer.is_closed());
    net.0.shutdown();
}
