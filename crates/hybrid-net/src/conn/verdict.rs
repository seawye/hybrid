//! The server thread's verdict on a login (`verifyLoginAndFinishConnectionSetup`): admitted
//! with the profile it logs in with, or refused.

use super::{Conn, End, Result, kick};
use crate::player::{LoginAnswer, LoginCheck};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::GameProfile;
use std::sync::Arc;

impl Conn {
    /// `verifyLoginAndFinishConnectionSetup`: the server thread admits or refuses the player
    /// (`canPlayerLogin`, plugins) before `LoginFinished`, so a refusal is a login disconnect;
    /// the profile the player logs in with (as the pre-login plugins left it).
    pub(super) async fn verify_login(
        &mut self,
        profile: GameProfile,
    ) -> Result<(bool, GameProfile)> {
        let verdict = self.login_check(profile)?;
        let verdict = match self.deadline {
            Some(deadline) => tokio::time::timeout_at(deadline, verdict)
                .await
                .map_err(|_| End::Timeout)?,
            None => verdict.await,
        };
        login_answer(verdict)
    }

    /// Hands the login of `profile` to the server thread; its answer arrives on the receiver.
    pub(super) fn login_check(
        &self,
        profile: GameProfile,
    ) -> Result<tokio::sync::oneshot::Receiver<LoginAnswer>> {
        let (answer, verdict) = tokio::sync::oneshot::channel();
        let check = LoginCheck {
            profile,
            address: self.addr,
            is_virtual: self.vouched.is_some(),
            memory: self.memory,
            proxy: self.standing,
            connection: Arc::downgrade(&self.details),
            answer,
        };
        if self.shared.logins.try_send(check).is_err() {
            return Err(kick(Component::translatable(
                "multiplayer.disconnect.server_full",
                vec![],
            )));
        }
        self.shared.wake_server();
        Ok(verdict)
    }
}

/// The server thread's answer to a login: whether it overrode its rules, the profile it admits.
pub(super) fn login_answer(
    verdict: std::result::Result<LoginAnswer, tokio::sync::oneshot::error::RecvError>,
) -> Result<(bool, GameProfile)> {
    match verdict {
        Ok(LoginAnswer::Admit {
            overridden,
            profile,
        }) => Ok((overridden, *profile)),
        Ok(LoginAnswer::Refuse(reason)) => Err(End::Kick(reason)),
        // The server dropped the check (it is stopping).
        Err(_) => Err(kick(Component::translatable(
            "multiplayer.disconnect.generic",
            vec![],
        ))),
    }
}
