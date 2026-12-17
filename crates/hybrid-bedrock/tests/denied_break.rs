//! A Bedrock client breaks a block under spawn protection in the `vanilla` profile: the server
//! denies the break without a block update (like Vanilla), and the frontend sets the block the
//! client removed back when the dig is acknowledged.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::time::Duration;

use hybrid_bedrock::Version;
use hybrid_bedrock::client::{
    self, AuthInput, Client, block_action, input_flag, packet_id as id,
};
use hybrid_server::{ServerBuilder, VanillaPack};

const TIMEOUT: Duration = Duration::from_secs(30);

/// Waits for a packet `pid` that `f` accepts.
async fn until(c: &mut Client, what: &str, pid: u32, mut f: impl FnMut(&[u8]) -> bool) -> Vec<u8> {
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        let (p, body) = c
            .next(TIMEOUT)
            .await
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(p != id::DISCONNECT, "{what}: disconnected");
        if p == pid && f(&body) {
            return body;
        }
    }
}

#[test]
fn break_denied_by_spawn_protection_is_set_back() {
    let version = Version::latest();
    let dir = std::env::temp_dir().join(format!(
        "hybrid-bedrock-denied-break-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("server.properties"),
        "view-distance=2\nonline-mode=false\nspawn-protection=16\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("hybrid.toml"),
        "profile = \"vanilla\"\n[bedrock]\nenabled = true\nonline-mode = false\n",
    )
    .unwrap();
    // Spawn protection needs an operator; the Bedrock player is none.
    std::fs::write(
        dir.join("ops.json"),
        r#"[{"uuid":"00000000-0000-0000-0000-000000000001","name":"Admin","level":4,"bypassesPlayerLimit":false}]"#,
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    let mut builder = ServerBuilder::new(dir.clone());
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = Client::connect_as(bedrock_addr, "2535400000000003", "Visitor", version)
            .await
            .expect("Bedrock login");
        let start = c.recv(id::START_GAME).await.expect("start_game");
        let (own_id, eye) = client::read_start_game(&start).unwrap();
        c.send(id::REQUEST_CHUNK_RADIUS, &[8, 8]).await.unwrap();
        until(&mut c, "spawn", id::PLAY_STATUS, |_| true).await;
        c.send(
            id::SET_LOCAL_PLAYER_AS_INITIALIZED,
            &[u8::try_from(own_id).unwrap()],
        )
        .await
        .unwrap();
        let feet = [
            eye[0].floor() as i32,
            (eye[1] - 1.62).round() as i32,
            eye[2].floor() as i32,
        ];
        let input = |tick: u64| AuthInput {
            pitch: 60.0,
            yaw: 0.0,
            position: eye,
            head_yaw: 0.0,
            move_vector: [0.0; 2],
            flags: 1 << input_flag::VERTICAL_COLLISION,
            tick,
            delta: [0.0; 3],
        };
        c.send(
            id::PLAYER_AUTH_INPUT,
            &client::auth_input(&input(1), version),
        )
        .await
        .unwrap();
        handle.console("gamemode creative .Visitor".into());
        until(&mut c, "creative", id::SET_PLAYER_GAME_TYPE, |b| b == [2]).await;

        // Creative breaks the grass two blocks east at once on the client; the server denies it.
        let target = [feet[0] + 2, feet[1] - 1, feet[2]];
        let grass = hybrid_data::block::BlockId::by_name("minecraft:grass_block")
            .unwrap()
            .default_state()
            .0;
        let grass = client::block_runtime_id(version, grass);
        let breaking = client::auth_input_breaking(
            &input(2),
            version,
            &[(block_action::START_BREAK, target, 1)],
            target,
            grass,
        );
        c.send(id::PLAYER_AUTH_INPUT, &breaking).await.unwrap();
        let update = until(&mut c, "block set back", id::UPDATE_BLOCK, |b| {
            client::read_update_block(b).is_some_and(|(p, _, layer)| p == target && layer == 0)
        })
        .await;
        assert_eq!(
            client::read_update_block(&update),
            Some((target, grass, 0)),
            "the grass is shown again"
        );
    });

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
