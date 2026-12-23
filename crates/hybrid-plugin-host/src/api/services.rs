//! `hybrid.services`: the host side of [`hybrid_abi::services`]. The providers live in
//! [`crate::services`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::services::*;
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

hybrid_abi::hybrid_services!(crate::api::generate::host_interface {
    global ServicesGlobal, read ServicesRead, write ServicesWrite, host ServicesHost;
});

use hybrid_abi::{ListSink, size_of, status};

use crate::api::{Error, HostCall, Result};
use crate::services::{Called, check, namespace, text_of, valid_priority};

/// The longest text `placeholder_resolve` takes, in bytes.
const MAX_TEXT: usize = 1 << 20;

/// A record of at least the size of `T` (the 1.0 records), or an error.
fn full<T>(size: u32, what: &'static str) -> Result<()> {
    if size < size_of::<T>() {
        return Err(Error::invalid(what));
    }
    Ok(())
}

fn priority(priority: u32) -> Result<()> {
    if valid_priority(priority) {
        Ok(())
    } else {
        Err(Error::invalid(
            "the priority is not one of service_priority",
        ))
    }
}

fn player_ptr(player: Option<&Uuid>) -> *const Uuid {
    player.map_or(std::ptr::null(), std::ptr::from_ref)
}

impl HostCall<'_> {
    fn economy(&self) -> Result<Called<EconomySpec>> {
        self.inner
            .contracts
            .economy
            .first(self.inner, None)
            .ok_or_else(|| Error::not_found("no plugin provides an economy"))
    }

    fn groups(&self) -> Result<Called<GroupsSpec>> {
        self.inner
            .contracts
            .groups
            .first(self.inner, None)
            .ok_or_else(|| Error::not_found("no plugin provides groups"))
    }

    /// The value of one placeholder, `None` when nobody resolves it.
    fn placeholder(&self, namespace: &str, params: &str, player: Option<&Uuid>) -> Option<String> {
        let called = self
            .inner
            .contracts
            .placeholders
            .first(self.inner, Some(namespace))?;
        let (s, value) = text_of(|out| {
            called.call(|spec, user| {
                // SAFETY: the provider's function with its data; the arguments are valid for the
                // call.
                unsafe { (spec.resolve)(user, player_ptr(player), Str::new(params), out) }
            })
        });
        (s == status::OK).then_some(value)
    }

    /// One balance change by the provider, with the result's size and reason checked.
    fn change(
        economy: &Called<EconomySpec>,
        kind: u32,
        account: Uuid,
        other: Uuid,
        currency: &str,
        amount: f64,
    ) -> Result<EconomyResult> {
        let mut result = EconomyResult {
            size: size_of::<EconomyResult>(),
            reason: economy_reason::FAILED,
            balance: f64::NAN,
        };
        let s = economy.call(|spec, user| {
            // SAFETY: the provider's function with its data; the arguments are valid for the
            // call.
            unsafe {
                (spec.change)(
                    user,
                    kind,
                    account,
                    other,
                    Str::new(currency),
                    amount,
                    &raw mut result,
                )
            }
        });
        check(s, "economy")?;
        result.size = size_of::<EconomyResult>();
        if result.reason > economy_reason::FAILED {
            result.reason = economy_reason::FAILED;
        }
        Ok(result)
    }

    /// A transfer as a withdrawal and a deposit, for a provider without its own: the
    /// withdrawal is paid back when the deposit fails, so no money appears or vanishes.
    fn transfer(
        economy: &Called<EconomySpec>,
        from: Uuid,
        to: Uuid,
        currency: &str,
        amount: f64,
    ) -> Result<EconomyResult> {
        let zero = Uuid::from_u128(0);
        let withdrawn = Self::change(
            economy,
            economy_change::WITHDRAW,
            from,
            zero,
            currency,
            amount,
        )?;
        if withdrawn.reason != economy_reason::SUCCESS {
            return Ok(withdrawn);
        }
        let deposit = Self::change(economy, economy_change::DEPOSIT, to, zero, currency, amount);
        if let Ok(deposited) = deposit
            && deposited.reason == economy_reason::SUCCESS
        {
            return Ok(withdrawn);
        }
        let refund = Self::change(
            economy,
            economy_change::DEPOSIT,
            from,
            zero,
            currency,
            amount,
        );
        let balance = match refund {
            Ok(r) if r.reason == economy_reason::SUCCESS => r.balance,
            _ => {
                log::error!(
                    "The economy took {amount} {currency} from {} for a transfer whose deposit \
                     failed, and refused to pay it back",
                    from.to_u128()
                );
                f64::NAN
            }
        };
        let reason = match deposit {
            Ok(r) => r.reason,
            Err(_) => economy_reason::FAILED,
        };
        Ok(EconomyResult {
            size: size_of::<EconomyResult>(),
            reason,
            balance,
        })
    }
}

impl ServicesHost for HostCall<'_> {
    fn placeholder_register(&self, spec: &PlaceholderSpec) -> Result<()> {
        full::<PlaceholderSpec>(spec.size, "the placeholder spec is too small")?;
        priority(spec.priority)?;
        // SAFETY: the plugin's string is valid for the call.
        let name = unsafe { crate::api::generate::str_arg(spec.namespace) }?;
        let name =
            namespace(name).ok_or_else(|| Error::invalid("invalid placeholder namespace"))?;
        self.inner
            .contracts
            .add_placeholders(self.plugin, name, *spec);
        Ok(())
    }

    fn placeholder_unregister(&self, name: &str) -> Result<()> {
        let name =
            namespace(name).ok_or_else(|| Error::invalid("invalid placeholder namespace"))?;
        if self.inner.contracts.remove_placeholders(self.plugin, &name) {
            Ok(())
        } else {
            Err(Error::not_found("the plugin provides no such namespace"))
        }
    }

    fn placeholder_resolve(&self, player: Option<&Uuid>, text: &str, flags: u32) -> Result<String> {
        if text.len() > MAX_TEXT {
            return Err(Error::new(status::LIMIT, "the text is longer than 1 MiB"));
        }
        let (head, tail) = if flags & placeholder_flag::BRACKETS != 0 {
            ('{', '}')
        } else {
            ('%', '%')
        };
        Ok(crate::services::replace(text, head, tail, |ns, params| {
            self.placeholder(ns, params, player)
        }))
    }

    fn placeholder_value(&self, name: &str, params: &str, player: Option<&Uuid>) -> Result<String> {
        let name =
            namespace(name).ok_or_else(|| Error::invalid("invalid placeholder namespace"))?;
        self.placeholder(&name, params, player)
            .ok_or_else(|| Error::not_found("nobody resolves the placeholder"))
    }

    fn economy_register(&self, spec: &EconomySpec) -> Result<()> {
        full::<EconomySpec>(spec.size, "the economy spec is too small")?;
        priority(spec.priority)?;
        self.inner.contracts.add_economy(self.plugin, *spec);
        Ok(())
    }

    fn economy_unregister(&self) -> Result<()> {
        if self.inner.contracts.remove(self.plugin, contract::ECONOMY) {
            Ok(())
        } else {
            Err(Error::not_found("the plugin provides no economy"))
        }
    }

    fn economy_has_account(&self, account: Uuid) -> Result<bool> {
        let economy = self.economy()?;
        let mut has = 0;
        let s = economy.call(|spec, user| {
            // SAFETY: the provider's function with its data and an output valid for the call.
            unsafe { (spec.has_account)(user, account, &raw mut has) }
        });
        check(s, "economy")?;
        Ok(has != 0)
    }

    fn economy_create_account(&self, account: Uuid) -> Result<()> {
        let economy = self.economy()?;
        let s = economy.call(|spec, user| {
            // SAFETY: the provider's function with its data.
            unsafe { (spec.create_account)(user, account) }
        });
        check(s, "economy")
    }

    fn economy_balance(&self, account: Uuid, currency: &str) -> Result<f64> {
        let economy = self.economy()?;
        let mut balance = f64::NAN;
        let s = economy.call(|spec, user| {
            // SAFETY: the provider's function with its data; arguments valid for the call.
            unsafe { (spec.balance)(user, account, Str::new(currency), &raw mut balance) }
        });
        check(s, "economy")?;
        Ok(balance)
    }

    fn economy_change(
        &self,
        kind: u32,
        account: Uuid,
        other: Uuid,
        currency: &str,
        amount: f64,
    ) -> Result<EconomyResult> {
        if !(economy_change::DEPOSIT..=economy_change::TRANSFER).contains(&kind) {
            return Err(Error::invalid("the kind is not one of economy_change"));
        }
        let economy = self.economy()?;
        if !amount.is_finite() || amount < 0.0 {
            return Ok(EconomyResult {
                size: size_of::<EconomyResult>(),
                reason: economy_reason::INVALID_AMOUNT,
                balance: f64::NAN,
            });
        }
        match Self::change(&economy, kind, account, other, currency, amount) {
            Err(e) if kind == economy_change::TRANSFER && e.code == status::UNSUPPORTED => {
                Self::transfer(&economy, account, other, currency, amount)
            }
            result => result,
        }
    }

    fn economy_text(&self, kind: u32, currency: &str, amount: f64) -> Result<String> {
        if !(economy_text::NAME..=economy_text::FORMAT).contains(&kind) {
            return Err(Error::invalid("the kind is not one of economy_text"));
        }
        let economy = self.economy()?;
        let (s, text) = text_of(|out| {
            economy.call(|spec, user| {
                // SAFETY: the provider's function with its data; arguments valid for the call.
                unsafe { (spec.text)(user, kind, Str::new(currency), amount, out) }
            })
        });
        check(s, "economy")?;
        Ok(text)
    }

    fn economy_digits(&self) -> Result<i32> {
        Ok(self.economy()?.spec.fractional_digits)
    }

    fn groups_register(&self, spec: &GroupsSpec) -> Result<()> {
        full::<GroupsSpec>(spec.size, "the groups spec is too small")?;
        priority(spec.priority)?;
        self.inner.contracts.add_groups(self.plugin, *spec);
        Ok(())
    }

    fn groups_unregister(&self) -> Result<()> {
        if self.inner.contracts.remove(self.plugin, contract::GROUPS) {
            Ok(())
        } else {
            Err(Error::not_found("the plugin provides no groups"))
        }
    }

    fn groups_list(
        &self,
        player: Option<&Uuid>,
        world: &str,
        out: &mut dyn FnMut(&Str),
    ) -> Result<()> {
        let groups = self.groups()?;
        let mut names: Vec<String> = Vec::new();
        let sink = ListSink::<Str> {
            size: size_of::<ListSink<Str>>(),
            state: std::ptr::from_mut(&mut names).cast(),
            push: push_name,
        };
        let s = groups.call(|spec, user| {
            // SAFETY: the provider's function with its data; arguments valid for the call.
            unsafe { (spec.list)(user, player_ptr(player), Str::new(world), &raw const sink) }
        });
        check(s, "groups")?;
        for name in &names {
            out(&Str::new(name));
        }
        Ok(())
    }

    fn groups_value(
        &self,
        player: Option<&Uuid>,
        group: &str,
        world: &str,
        kind: u32,
        key: &str,
    ) -> Result<String> {
        if !(group_value::PRIMARY_GROUP..=group_value::META).contains(&kind) {
            return Err(Error::invalid("the kind is not one of group_value"));
        }
        let groups = self.groups()?;
        let (s, text) = text_of(|out| {
            groups.call(|spec, user| {
                // SAFETY: the provider's function with its data; arguments valid for the call.
                unsafe {
                    (spec.value)(
                        user,
                        player_ptr(player),
                        Str::new(group),
                        Str::new(world),
                        kind,
                        Str::new(key),
                        out,
                    )
                }
            })
        });
        check(s, "groups")?;
        Ok(text)
    }

    fn groups_listen(&self, listener: &GroupsListener) -> Result<()> {
        full::<GroupsListener>(listener.size, "the groups listener is too small")?;
        self.inner.contracts.listen(self.plugin, *listener);
        Ok(())
    }

    fn groups_changed(&self, player: Option<&Uuid>, group: &str) -> Result<()> {
        if !self.inner.contracts.groups.has(self.plugin.local) {
            return Err(Error::new(
                status::DENIED,
                "only a groups provider reports changes",
            ));
        }
        let listeners: Vec<_> = self
            .inner
            .contracts
            .listeners
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter_map(|l| {
                Some((
                    self.inner.plugin(l.plugin)?,
                    l.spec.0,
                    std::sync::Arc::clone(&l.user),
                ))
            })
            .collect();
        for (plugin, spec, user) in listeners {
            plugin.call_provider(|| {
                // SAFETY: the listener's function with its data; arguments valid for the call.
                unsafe { (spec.changed)(user.ptr(), player_ptr(player), Str::new(group)) };
                status::OK
            });
        }
        Ok(())
    }

    fn protection_register(&self, spec: &ProtectionSpec) -> Result<()> {
        full::<ProtectionSpec>(spec.size, "the protection spec is too small")?;
        priority(spec.priority)?;
        self.inner.contracts.add_protection(self.plugin, *spec);
        Ok(())
    }

    fn protection_unregister(&self) -> Result<()> {
        if self
            .inner
            .contracts
            .remove(self.plugin, contract::PROTECTION)
        {
            Ok(())
        } else {
            Err(Error::not_found("the plugin provides no protection"))
        }
    }

    fn may(&self, query: &ProtectionQuery) -> Result<bool> {
        full::<ProtectionQuery>(query.size, "the protection query is too small")?;
        if !(protection_action::PLACE..=protection_action::ENTER).contains(&query.action) {
            return Err(Error::invalid("the action is not one of protection_action"));
        }
        for provider in self.inner.contracts.protection.ordered(self.inner, None) {
            let mut answer = protection_answer::ABSTAIN;
            let s = provider.call(|spec, user| {
                // SAFETY: the provider's function with its data; arguments valid for the call.
                unsafe { (spec.check)(user, query, &raw mut answer) }
            });
            match (s, answer) {
                (status::OK, protection_answer::ABSTAIN) => {}
                (status::OK, protection_answer::ALLOW) => return Ok(true),
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    fn providers(&self, which: u32, out: &mut dyn FnMut(&ServiceProvider)) -> Result<()> {
        let services = &self.inner.contracts;
        let entries = match which {
            contract::PLACEHOLDERS => services.placeholders.entries(),
            contract::ECONOMY => services.economy.entries(),
            contract::GROUPS => services.groups.entries(),
            contract::PROTECTION => services.protection.entries(),
            contract::AUDIO => services.audio.entries(),
            _ => return Err(Error::invalid("the contract is not one of contract")),
        };
        for (plugin, priority, name) in entries {
            let Some(plugin) = self.inner.plugin(plugin) else {
                continue;
            };
            out(&ServiceProvider {
                size: size_of::<ServiceProvider>(),
                contract: which,
                priority,
                plugin: Str::new(plugin.id()),
                name: Str::new(&name),
            });
        }
        Ok(())
    }
}

/// Largest number of groups taken from one provider call.
const MAX_GROUPS: usize = 10_000;

unsafe extern "C" fn push_name(state: *mut std::ffi::c_void, name: *const Str) {
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the host passes its own `Vec<String>` as state for the call.
        let Some(out) = (unsafe { state.cast::<Vec<String>>().as_mut() }) else {
            return;
        };
        // SAFETY: the plugin passes a string record valid for the call, or null; its string
        // is valid for the call.
        if let Some(s) = unsafe { name.as_ref() }.and_then(|n| unsafe { n.to_str() })
            && out.len() < MAX_GROUPS
        {
            out.push(s.to_owned());
        }
    });
}
