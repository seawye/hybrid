//! `hybrid.hosting`: the host side of [`hybrid_abi::hosting`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::hosting::*;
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

hybrid_abi::hybrid_hosting!(crate::api::generate::host_interface {
    global HostingGlobal, read HostingRead, write HostingWrite, host HostingHost;
});

use crate::api::{Error, HostCall, Result};
use hybrid_abi::status;

impl HostingHost for HostCall<'_> {
    fn set_hosted(&self, plugins: &[HostedPlugin]) -> Result<()> {
        if plugins.len() > hosting_limits::MAX_HOSTED_PLUGINS as usize {
            return Err(Error::invalid("too many hosted plugins"));
        }
        // SAFETY: the records and their strings are valid for the call.
        let entries = unsafe { copy_hosted(plugins) }
            .ok_or_else(|| Error::invalid("a hosted plugin record is invalid"))?;
        self.inner.set_hosted(self.plugin.local, entries);
        Ok(())
    }

    fn vanilla_server_jar(&self) -> Result<String> {
        let provider = self.inner.settings.server_jar.as_ref().ok_or_else(|| {
            Error::new(
                status::UNSUPPORTED,
                "the server runs without Mojang's server jar",
            )
        })?;
        (provider.0)()
            .map(|path| path.to_string_lossy().into_owned())
            .map_err(|e| {
                log::error!("[{}] Mojang's server jar: {e}", self.plugin.id());
                Error::new(status::ERROR, e)
            })
    }

    fn add_child(&self, child: &ChildPlugin) -> Result<PluginId> {
        self.inner.add_child(self.plugin, child)
    }

    fn remove_child(&self, child: PluginId) -> Result<()> {
        self.inner.remove_child(self.plugin, child)
    }

    fn set_child_state(&self, child: PluginId, state: u32) -> Result<()> {
        self.inner.set_child_state(self.plugin, child, state)
    }

    fn set_hang_report(&self, report: Option<&HangReport>) -> Result<()> {
        let report = match report {
            None => None,
            Some(r) => {
                if usize::try_from(r.size).unwrap_or(0) < size_of::<HangReport>() {
                    return Err(Error::invalid("the hang report record is too small"));
                }
                Some((
                    r.write,
                    crate::user::UserData::contained(self.plugin, r.user, r.drop),
                ))
            }
        };
        crate::hang_report::set(self.plugin, report)
    }
}

/// Checks and copies a hosting plugin's records of the plugins it hosts; `None` when one is
/// invalid.
///
/// # Safety
/// The strings of the records are valid for the call.
pub(crate) unsafe fn copy_hosted(records: &[HostedPlugin]) -> Option<Vec<crate::PluginEntry>> {
    const SHORT: usize = 256;
    const LONG: usize = 4096;
    let text = |s: Str, limit: usize| -> Option<String> {
        // SAFETY: guaranteed by the caller.
        let s = unsafe { s.to_str() }?;
        (s.len() <= limit).then(|| s.to_owned())
    };
    let mut entries = Vec::with_capacity(records.len());
    for raw in records {
        if usize::try_from(raw.size).unwrap_or(0) < size_of::<HostedPlugin>() {
            return None;
        }
        let name = text(raw.name, SHORT)?;
        if name.trim().is_empty() {
            return None;
        }
        let authors = text(raw.authors, LONG)?;
        entries.push(crate::PluginEntry {
            group: Some(text(raw.group, SHORT)?).filter(|g| !g.is_empty()),
            name,
            version: text(raw.version, SHORT)?,
            description: text(raw.description, LONG)?,
            authors: authors
                .split(", ")
                .filter(|a| !a.trim().is_empty())
                .map(str::to_owned)
                .collect(),
            website: text(raw.website, SHORT)?,
            enabled: raw.enabled != 0,
            reason: String::new(),
        });
    }
    Some(entries)
}
