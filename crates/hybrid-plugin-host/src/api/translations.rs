//! `hybrid.translations`: the host side of [`hybrid_abi::translations`]. The patterns
//! live in [`crate::packets::translations`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::translations::*;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

hybrid_abi::hybrid_translations!(crate::api::generate::host_interface {
    global TranslationsGlobal, read TranslationsRead, write TranslationsWrite, host TranslationsHost;
});

use hybrid_abi::status;

use crate::api::{Error, HostCall, Result};
use crate::packets::translations::{Refused, locale_name};

impl HostCall<'_> {
    /// Publishes the host's packet interest again when translations started or ended.
    fn changed(&self, changed: bool) {
        if changed {
            self.inner.packets.republish();
        }
    }
}

fn refused(r: Refused) -> Error {
    match r {
        Refused::Invalid(why) => Error::invalid(why),
        Refused::Limit => Error::new(status::LIMIT, "too many translations"),
    }
}

impl TranslationsHost for HostCall<'_> {
    fn add(&self, locale: &str, json: &[u8]) -> Result<()> {
        let translations = &self.inner.packets.translations;
        let changed = translations
            .register(self.plugin.local, locale, json)
            .map_err(refused)?;
        self.changed(changed);
        Ok(())
    }

    fn set_default_locale(&self, locale: &str) -> Result<()> {
        let translations = &self.inner.packets.translations;
        let changed = translations
            .set_default(self.plugin.local, locale)
            .map_err(refused)?;
        self.changed(changed);
        Ok(())
    }

    fn clear(&self) -> Result<()> {
        let changed = self.inner.packets.translations.clear(self.plugin.local);
        self.changed(changed);
        Ok(())
    }

    fn pattern(&self, key: &str, locale: &str) -> Result<String> {
        let locale = locale_name(locale).ok_or_else(|| Error::invalid("invalid locale"))?;
        self.inner
            .packets
            .translations
            .catalog()
            .pattern(key, &locale)
            .map(|p| p.raw().to_owned())
            .ok_or_else(|| Error::not_found("no plugin has a pattern of the key"))
    }
}
