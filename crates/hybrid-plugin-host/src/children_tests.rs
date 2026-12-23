//! Child plugin tests: their ids, their config file and the permission nodes they may set.

#![allow(clippy::expect_used, reason = "a test: a failed step fails it")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use hybrid_abi::commands::{self as cmd, permission_default};
use hybrid_abi::hosting::{ChildPlugin, HostedPlugin};
use hybrid_abi::{Items, PluginId, Str, size_of, status};
use hybrid_platform::fs;

use crate::api::HostCall;
use crate::api::commands::CommandsHost as _;
use crate::api::data::DataHost as _;
use crate::api::hosting::HostingHost as _;
use crate::api::route::tests::plugin_named;
use crate::{Plugin, PluginHost, permissions};

fn spec(id: &'static str) -> ChildPlugin {
    ChildPlugin {
        size: size_of::<ChildPlugin>(),
        id: Str::new(id),
        name: Str::new(id),
        version: Str::new("1"),
        description: Str::EMPTY,
        authors: Str::EMPTY,
        website: Str::EMPTY,
        group: Str::new("WASM"),
        flags: 0,
        sha256: Str::EMPTY,
    }
}

/// A host with the plugin `layer`, whose children live in a folder of their own per test.
struct Hosted {
    host: PluginHost,
    layer: Arc<Plugin>,
    dir: PathBuf,
}

impl Hosted {
    fn new(name: &str) -> Hosted {
        let dir = hybrid_platform::env::temp_dir().join(format!(
            "hybrid-children-{name}-{}",
            hybrid_platform::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok());
        let host = PluginHost::empty();
        let mut layer = plugin_named(&host, "layer", None);
        let mut plugins = host.inner.plugins.write().expect("the plugins");
        plugins.clear();
        Arc::get_mut(&mut layer)
            .expect("the only one")
            .data_dir
            .clone_from(&dir);
        plugins.push(Arc::clone(&layer));
        drop(plugins);
        Hosted { host, layer, dir }
    }

    fn add(&self, id: &'static str) -> Result<PluginId, String> {
        self.host
            .inner
            .add_child(&self.layer, &spec(id))
            .map_err(|e| e.message().to_owned())
    }

    fn child(&self, id: &'static str) -> Arc<Plugin> {
        let child = self.add(id).expect("the child is added");
        self.host.inner.plugin(child & 0xffff).expect("the child")
    }

    fn call<'a>(&'a self, plugin: &'a Arc<Plugin>) -> HostCall<'a> {
        HostCall {
            inner: &self.host.inner,
            plugin,
        }
    }

    fn register(&self, plugin: &Arc<Plugin>, node: &str, default: u32) -> i32 {
        self.call(plugin)
            .register_permission(node, default)
            .map_or_else(|e| e.code, |()| status::OK)
    }

    fn everyone_has(&self, node: &str) -> bool {
        permissions::has_permission(&self.host.inner, 1, node, false, None)
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_child_does_not_get_a_folder_of_the_package() {
    let hosted = Hosted::new("ids");
    for id in ["native", "lang", "data", "assets", "con", "com1"] {
        let refused = hosted.add(id);
        assert!(
            refused.as_ref().is_err_and(|e| e.contains("reserved")),
            "{id}: {refused:?}"
        );
        assert!(!hosted.dir.join(id).exists(), "{id}");
    }
    assert!(hosted.add("natives").is_ok());
    assert!(hosted.dir.join("natives").is_dir());
}

#[test]
fn a_child_sets_defaults_only_of_nodes_nobody_else_has() {
    let hosted = Hosted::new("nodes");
    let guest = hosted.child("my-shop");
    let other = hosted.child("warps");
    let native = plugin_named(&hosted.host, "claims", None);
    let bukkit = HostedPlugin {
        size: size_of::<HostedPlugin>(),
        enabled: 1,
        group: Str::new("Bukkit"),
        name: Str::new("LuckPerms"),
        version: Str::new("5"),
        description: Str::EMPTY,
        authors: Str::EMPTY,
        website: Str::EMPTY,
    };
    assert!(hosted.call(&native).set_hosted(&[bukkit]).is_ok());
    let everyone = permission_default::TRUE;
    for node in [
        "minecraft.command.op",
        "Minecraft.Command.op",
        "bukkit.command.plugins",
        "hybrid.command.restart",
        "vanillite.command.restart",
        "*",
        "claims.admin",
        "warps.set",
        "luckperms.user.permission.set",
    ] {
        assert_eq!(
            hosted.register(&guest, node, everyone),
            status::DENIED,
            "{node}"
        );
        assert!(!hosted.everyone_has(node) || node == "bukkit.command.plugins");
    }
    for node in ["my-shop.use", "myshop.use", "my_shop.sell", "shop.buy"] {
        assert_eq!(
            hosted.register(&guest, node, everyone),
            status::OK,
            "{node}"
        );
        assert!(hosted.everyone_has(node), "{node}");
    }
    // A node another plugin registered stays as that one registered it.
    assert_eq!(
        hosted.register(&other, "shop.buy", permission_default::FALSE),
        status::DENIED
    );
    assert!(hosted.everyone_has("shop.buy"));
    // The server's own nodes stay free to native plugins.
    assert_eq!(
        hosted.register(&native, "minecraft.command.help", everyone),
        status::OK
    );
    assert!(hosted.everyone_has("minecraft.command.help"));
    // What a child registered goes with it.
    assert!(
        hosted
            .host
            .inner
            .remove_child(&hosted.layer, guest.abi_id)
            .is_ok()
    );
    assert!(!hosted.everyone_has("my-shop.use"));
    assert_eq!(hosted.register(&other, "shop.buy", everyone), status::OK);
}

#[test]
fn a_child_config_is_a_file_of_its_folder() {
    let hosted = Hosted::new("config");
    let guest = hosted.child("notes");
    assert!(guest.config_load("greeting = \"hi\"\n").is_ok());
    assert!(guest.config_set("greeting", "\"hello\"").is_ok());
    assert!(guest.config_save().is_ok());
    let config = hosted.dir.join("notes").join("config.toml");
    let saved = fs::read_to_string(&config).unwrap_or_default();
    assert_eq!(saved.trim(), "greeting = \"hello\"");
    assert_eq!(files(&hosted.dir.join("notes")), ["config.toml"]);

    // A link in its place leads nowhere, whether its target exists or not.
    let outside = hosted.dir.join("outside.toml");
    let link = |to: &str| {
        let _ = fs::remove_file(&config);
        fs::symlink(Path::new(to), &config, false).is_ok()
    };
    if !link("../new.toml") {
        return; // no links on this system
    }
    assert!(guest.config_load("written = true\n").is_err());
    assert!(!hosted.dir.join("new.toml").exists());
    assert!(fs::write(&outside, "secret = 1\n").is_ok());
    assert!(link("../outside.toml"));
    assert!(guest.config_load("").is_err());
    assert!(guest.config_save().is_ok());
    let kept = fs::read_to_string(&outside).unwrap_or_default();
    assert_eq!(kept, "secret = 1\n");
}

#[test]
#[cfg_attr(miri, ignore = "fills tables of thousands of entries")]
fn a_child_has_a_share_of_the_tables() {
    let hosted = Hosted::new("quota");
    let guest = hosted.child("many");
    let native = plugin_named(&hosted.host, "native-many", None);
    let count = |plugin: &Arc<Plugin>, name: &str| {
        let add = |i: &u32| hosted.register(plugin, &format!("{name}.n{i}"), 0) == status::OK;
        (0..5000).take_while(add).count()
    };
    assert_eq!(count(&guest, "many"), 4096);
    assert_eq!(hosted.register(&guest, "many.n1", 1), status::OK);
    assert_eq!(count(&native, "native"), 5000);

    let call = hosted.call(&guest);
    let key = |i: &u32| call.key(&format!("many:quota_{i}")).is_ok();
    assert_eq!((0..20_000).take_while(key).count(), 16_384);
    assert!(
        call.key("many:quota_1").is_ok(),
        "a key there is stays free"
    );
    assert!(hosted.call(&native).key("many:quota_20000").is_ok());
}

#[test]
fn a_child_loaded_while_the_server_runs_adds_its_commands() {
    let hosted = Hosted::new("commands");
    let inner = &hosted.host.inner;
    let add = |plugin: &Arc<Plugin>, name: &'static str| {
        let nodes = [cmd::CommandNode {
            parent: cmd::node_index::ROOT,
            kind: cmd::node::LITERAL,
            name: Str::new(name),
            arg_type: 0,
            has_min: 0,
            min: 0.0,
            has_max: 0,
            max: 0.0,
            level: 0,
            permission: Str::EMPTY,
            executes: 1,
            suggests: 0,
        }];
        let spec = cmd::CommandSpec {
            size: size_of::<cmd::CommandSpec>(),
            nodes: Items::new(&nodes),
            execute,
            suggest: None,
            user: std::ptr::null_mut(),
            flags: 0,
            registries: Items::new(&[]),
        };
        let added = inner.commands.register(inner, plugin, &spec);
        added.expect("the command is added");
    };
    let names = |trees: Vec<crate::CommandTree>| -> Vec<String> {
        trees.into_iter().map(|t| t.root.name).collect()
    };
    add(&hosted.child("early"), "early");
    assert!(!hosted.host.late_commands_pending());
    assert_eq!(names(hosted.host.command_trees()), ["early"]);
    inner.phase.store(crate::RUNNING, Ordering::Release);

    // Its first load removes nothing, so no rebuild brings its commands.
    add(&hosted.child("granted"), "shop");
    assert!(hosted.host.late_commands_pending());
    assert!(!hosted.host.take_commands_rebuild());
    let late = hosted.host.late_command_trees().expect("a late tree");
    assert_eq!(names(late), ["shop"]);
}

extern "C" fn execute(
    _user: *mut std::ffi::c_void,
    _ctx: hybrid_abi::Ctx,
    _invocation: *const cmd::CommandInvocation,
    _result: *mut i32,
) -> hybrid_abi::Status {
    status::OK
}

fn files(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).expect("the folder");
    let names = entries.flatten().map(|e| e.file_name());
    names.map(|n| n.to_string_lossy().into_owned()).collect()
}
