//! `hybrid.bedrock` for plugins: players who joined through the Bedrock frontend,
//! and their forms.

use hybrid_abi::bedrock::{BedrockPlayer, form_limits};
use hybrid_abi::{Str, Uuid as AbiUuid, status};
use hybrid_plugin_host::api::{BedrockGlobal, Caller, Error, Result};

use super::Services;

impl BedrockGlobal for Services {
    fn player(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        out: &mut dyn FnMut(&BedrockPlayer),
    ) -> Result<()> {
        let global = self.live()?;
        let b = global
            .bedrock()
            .and_then(|f| f.player(player.to_u128()))
            .ok_or_else(|| Error::not_found("not a Bedrock player"))?;
        out(&BedrockPlayer {
            size: hybrid_abi::size_of::<BedrockPlayer>(),
            xuid: Str::new(&b.xuid),
            username: Str::new(&b.gamertag),
            java_name: Str::new(&b.java_name),
            version: Str::new(&b.version),
            language: Str::new(&b.language),
            device_model: Str::new(&b.device_model),
            device_os: b.device_os,
            ui_profile: b.ui_profile,
            input_mode: b.input_mode,
        });
        Ok(())
    }

    fn send_form(&self, _caller: &Caller<'_>, player: AbiUuid, json: &str) -> Result<u32> {
        if json.len() > form_limits::MAX_FORM_JSON as usize {
            return Err(Error::invalid("the form is too large"));
        }
        let global = self.live()?;
        let forms = global
            .bedrock()
            .ok_or_else(|| Error::not_found("not a Bedrock player"))?;
        forms
            .send_json(player.to_u128(), json)
            .map_err(|e| match e {
                hybrid_bedrock::SendError::NotFound => Error::not_found("not a Bedrock player"),
                hybrid_bedrock::SendError::Invalid => {
                    Error::invalid("the form is no valid form JSON")
                }
                hybrid_bedrock::SendError::Full => {
                    Error::new(status::ERROR, "too many open forms")
                }
            })
    }
}
