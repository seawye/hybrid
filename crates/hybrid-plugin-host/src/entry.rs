//! A plugin library's entry: its plugin info.

use std::path::Path;

use hybrid_abi::{self as abi, Status, plugin_flag};

use crate::loader::{self, Manifest};

/// What the host keeps of a plugin's info.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    /// [`plugin_flag`] bits.
    pub(crate) flags: u32,
    load: abi::LoadFn,
    pub(crate) enable: abi::LifecycleFn,
    pub(crate) disable: abi::LifecycleFn,
    pub(crate) save_state: Option<abi::SaveStateFn>,
    pub(crate) restore_state: Option<abi::RestoreStateFn>,
}

impl Entry {
    /// Calls the plugin's `load` with the host's root table.
    ///
    /// # Safety
    /// `load` must be the validated entry of a plugin with the id `plugin`.
    pub(crate) unsafe fn load(&self, plugin: abi::PluginId) -> Status {
        // SAFETY: guaranteed by the caller; the root table is static.
        unsafe { (self.load)(&raw const crate::api::root::ROOT, plugin) }
    }

    /// The entry of a child plugin (`hosting.add_child`): its hosting plugin runs its
    /// lifecycle, so the host's calls do nothing.
    pub(crate) fn child(flags: u32) -> Entry {
        Entry {
            flags: flags & plugin_flag::REGION_SAFE,
            load: child_load,
            enable: child_lifecycle,
            disable: child_lifecycle,
            save_state: None,
            restore_state: None,
        }
    }

    /// Whether the plugin runs `enable` and `disable` on the exclusive owner (every world).
    pub(crate) fn exclusive_lifecycle(&self) -> bool {
        self.flags & plugin_flag::EXCLUSIVE_LIFECYCLE != 0
    }

    /// Whether the host calls the plugin on one thread at a time: unless its manifest or its
    /// info ([`plugin_flag::CONCURRENT`]) says it may be called concurrently.
    pub(crate) fn serialized(&self, manifest: &Manifest) -> bool {
        manifest.threading == loader::Threading::Serialized
            && self.flags & plugin_flag::CONCURRENT == 0
    }

    /// Whether the plugin's log messages name their source themselves
    /// ([`plugin_flag::NAMED_LOG`]).
    pub(crate) fn named_log(&self) -> bool {
        self.flags & plugin_flag::NAMED_LOG != 0
    }
}

extern "C" fn child_load(_root: *const abi::HostRoot, _plugin: abi::PluginId) -> Status {
    abi::status::OK
}

extern "C" fn child_lifecycle(_ctx: abi::Ctx) -> Status {
    abi::status::OK
}

/// Opens a library and reads and validates its plugin info.
pub(crate) fn open(
    library: &Path,
    manifest: &Manifest,
    data_version: i32,
) -> Result<Entry, String> {
    if !hybrid_platform::dylib::DYNAMIC {
        return Err("native plugins are not available on this platform".into());
    }
    // SAFETY: loading a library runs its initialisers: plugins are trusted code (architecture
    // 6.5). The library is never unloaded once it is valid (`keep` below), so everything it
    // hands out stays valid.
    let lib = unsafe { hybrid_platform::dylib::Library::open(library) }
        .map_err(|e| format!("cannot load {}: {e}", library.display()))?;
    // SAFETY: the symbol has an entry type of the ABI by contract; checked by its results below.
    let entry: abi::EntryFn = unsafe { lib.symbol(abi::ENTRY_SYMBOL.as_bytes()) }
        .ok_or_else(|| format!("{} exports no {}", library.display(), abi::ENTRY_SYMBOL))?;
    let entry = open_static(entry, manifest, data_version)?;
    lib.keep();
    Ok(entry)
}

/// Reads and validates plugin info from a statically linked entry point (built-in plugins).
pub(crate) fn open_static(
    entry: abi::EntryFn,
    manifest: &Manifest,
    data_version: i32,
) -> Result<Entry, String> {
    // SAFETY: the entry returns a pointer to static plugin info, or null.
    let info = unsafe { entry() };
    if info.is_null() {
        return Err("the plugin returned no plugin info".into());
    }
    // SAFETY: non-null and static; every version of the record starts with its size and the
    // ABI version.
    let (size, major, minor) =
        unsafe { ((*info).size as usize, (*info).abi_major, (*info).abi_minor) };
    loader::check_abi(major, minor)?;
    check_size::<abi::PluginInfo>(size)?;
    // SAFETY: non-null, static and at least as large as this version's record.
    let info = unsafe { *info };
    loader::validate(
        &loader::Built {
            abi: (info.abi_major, info.abi_minor),
            panic_strategy: info.panic_strategy,
            target: info.target,
            data_version: info.data_version,
        },
        manifest,
        data_version,
    )?;
    Ok(Entry {
        flags: info.flags,
        load: info.load,
        enable: info.enable,
        disable: info.disable,
        save_state: info.save_state,
        restore_state: info.restore_state,
    })
}

fn check_size<T>(size: usize) -> Result<(), String> {
    if size < size_of::<T>() {
        return Err(format!(
            "the plugin info has {size} bytes, expected {}",
            size_of::<T>()
        ));
    }
    Ok(())
}
