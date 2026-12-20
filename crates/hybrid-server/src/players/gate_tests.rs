use hybrid_protocol::frame::encode_body;
use hybrid_protocol::packets::play::clientbound::Disconnect;
use hybrid_protocol::text::Component;

/// #199: before `login` a client has no level; a broadcast `set_time` that reached it there
/// ended in "Network Protocol Error". Only a kick passes the gate before `login`.
#[test]
fn only_disconnect_reaches_a_client_before_login() {
    let kick = encode_body(&Disconnect {
        reason: Component::text("bye"),
    });
    let chat = encode_body(
        &hybrid_protocol::packets::play::clientbound::SystemChat {
            content: Component::text("hi"),
            overlay: false,
        },
    );
    assert!(crate::net_sink::passes_gate(false, &kick));
    assert!(!crate::net_sink::passes_gate(false, &chat));
    assert!(crate::net_sink::passes_gate(true, &chat));
    assert!(crate::net_sink::passes_gate(true, &kick));
}
