//! The answers to plugin forms of Bedrock players, handed to the plugins.

use std::sync::Weak;

use crate::PluginFrame;

/// Hands the answers to plugin forms of Bedrock players to the plugins, in the next global
/// pre-phase (on the global owner, not on the frontend's threads).
#[derive(Debug)]
pub struct BedrockForms(pub Weak<dyn PluginFrame>);

impl hybrid_bedrock::FormHandler for BedrockForms {
    fn response(&self, _player: u128, _id: u32, _response: hybrid_bedrock::forms::FormResponse) {
    }

    fn raw_response(&self, player: u128, id: u32, data: Option<&str>) {
        let Some(global) = self.0.upgrade() else {
            return;
        };
        if !global
            .plugin()
            .plugins
            .wants(hybrid_abi::events::event::BEDROCK_FORM_RESPONSE)
        {
            return;
        }
        let data = data.map(str::to_owned);
        global.queue_global(Box::new(move |global| {
            global
                .plugin()
                .plugins
                .bedrock_form_response(player, id, data.as_deref());
        }));
    }
}
