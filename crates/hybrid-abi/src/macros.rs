//! The two declaration macros of the ABI: [`decl!`] for type aliases, constant groups and
//! records, [`interface!`] for the function tables of the interfaces. Both record every declaration with
//! its documentation as data ([`crate::layout`]), from which the snapshots, the C header, the
//! reference documentation and the bindings of other languages are generated.

/// Declares type aliases, constant groups and `repr(C)` records, and records each declaration
/// in a `declared` module of the invoking module (`TYPES`, `GROUPS`, `CONSTS`, `STRUCTS`).
macro_rules! decl {
    (
        types { $( $(#[doc = $tdoc:literal])* pub type $tname:ident = $tty:ty; )* }
        consts { $(
            $(#[doc = $cdoc:literal])* pub mod $cmod:ident: $cty:ty {
                $( $(#[doc = $vdoc:literal])* $cname:ident = $cvalue:expr, )*
            }
        )* }
        structs { $(
            $(#[doc = $sdoc:literal])* pub struct $sname:ident {
                $( $(#[doc = $fdoc:literal])* pub $fname:ident: $fty:ty, )*
            }
        )* }
    ) => {
        $( $(#[doc = $tdoc])* pub type $tname = $tty; )*
        $(
            $(#[doc = $cdoc])* pub mod $cmod {
                #[allow(unused_imports, reason = "the constants may name the module's types")]
                use super::*;
                $( $(#[doc = $vdoc])* pub const $cname: $cty = $cvalue; )*
            }
        )*
        $(
            $(#[doc = $sdoc])*
            #[repr(C)]
            #[derive(Clone, Copy, Debug)]
            pub struct $sname { $( $(#[doc = $fdoc])* pub $fname: $fty, )* }
        )*

        /// The declarations of this module as data.
        pub(crate) mod declared {
            #[allow(unused_imports, reason = "only modules with records use the types")]
            use super::*;
            use $crate::layout;

            pub(crate) const TYPES: &[layout::TypeLayout] = &[
                $( layout::TypeLayout {
                    name: stringify!($tname),
                    definition: stringify!($tty),
                    docs: &[$($tdoc),*],
                }, )*
            ];

            pub(crate) const GROUPS: &[layout::GroupLayout] = &[
                $( layout::GroupLayout {
                    name: stringify!($cmod),
                    ty: stringify!($cty),
                    docs: &[$($cdoc),*],
                }, )*
            ];

            pub(crate) const CONSTS: &[layout::ConstLayout] = &[
                $( $( layout::ConstLayout {
                    name: concat!(stringify!($cmod), "::", stringify!($cname)),
                    ty: stringify!($cty),
                    #[allow(clippy::cast_lossless, clippy::cast_possible_wrap, reason = "constants of every integer type are recorded as i64; u64 flags keep their bits")]
                    value: $cmod::$cname as i64,
                    docs: &[$($vdoc),*],
                }, )* )*
            ];

            pub(crate) const STRUCTS: &[layout::StructLayout] = &[
                $( layout::StructLayout {
                    name: stringify!($sname),
                    size: core::mem::size_of::<$sname>(),
                    align: core::mem::align_of::<$sname>(),
                    docs: &[$($sdoc),*],
                    fields: &[ $( layout::FieldLayout {
                        name: stringify!($fname),
                        ty: stringify!($fty),
                        offset: core::mem::offset_of!($sname, $fname),
                        docs: &[$($fdoc),*],
                    }, )* ],
                }, )*
            ];
        }
    };
}

/// Declares an interface: its `repr(C)` function table, its layout and an exported
/// macro that hands the definition to code generators of other crates (the host's shims and
/// traits, the SDK's raw layer).
///
/// ```text
/// interface! {
///     /// Docs.
///     pub interface Players = "hybrid.players" (1, 0), export hybrid_players {
///         /// Docs.
///         fn send_message(plugin: PluginId, player: Uuid, text: Text) [global];
///         /// Docs.
///         fn name(plugin: PluginId, player: Uuid) -> Str [global];
///     }
/// }
/// ```
///
/// A parameter type is a name with at most one type argument (`Uuid`, `In<Location>`). The
/// optional result after `->` becomes a last parameter `out` of the C function: `Str` a
/// `*mut StrBuf`, `Bytes` a `*const ByteSink`, `Each<T>` a `*const ListSink<T>` and any other
/// type `T` a `*mut T`. The owner annotation in brackets says who may call it:
///
/// - `[global]`: first parameter `plugin: PluginId`, thread-safe, answered by the server;
/// - `[read(x)]`, `[write(x)]`: first parameter `ctx: Ctx`, valid only in a callback whose
///   context owns the subject `x` (an entity's UUID, a world handle, or `world, pos` for a
///   block); `[read]` answers from a read-only context too;
/// - `[host]`: answered by the plugin host itself (registration, scheduling, events).
macro_rules! interface {
    ($($body:tt)*) => { $crate::macros::interface_impl! { [$] $($body)* } };
}

/// The body of [`interface!`]; `$d` is a `$` token for the exported macro.
macro_rules! interface_impl {
    (
        [$d:tt]
        $(#[doc = $idoc:literal])*
        pub interface $table:ident = $name:literal ($major:literal, $minor:literal), export $export:ident {
            $(
                $(#[doc = $fdoc:literal])*
                fn $fname:ident ( $( $pname:ident : $pty:ident $(< $parg:ident >)? ),* $(,)? )
                    $( -> $rty:ident $(< $rarg:ident >)? )?
                    [ $($owner:tt)* ];
            )*
        }
    ) => {
        $(#[doc = $idoc])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug)]
        pub struct $table {
            /// Size of this table in bytes.
            pub size: u32,
            /// The interface's major version.
            pub major: u16,
            /// The interface's minor version.
            pub minor: u16,
            $(
                $(#[doc = $fdoc])*
                pub $fname: unsafe extern "C" fn(
                    $( $pname: $pty $(< $parg >)?, )*
                    $( out: $crate::OutParam<$rty $(< $rarg >)?>, )?
                ) -> Status,
            )*
        }

        impl $table {
            /// The interface's name.
            pub const NAME: &'static str = $name;
            /// The interface's major version.
            pub const MAJOR: u16 = $major;
            /// The interface's minor version: the functions of the table.
            pub const MINOR: u16 = $minor;
            /// The interface as data.
            pub const LAYOUT: $crate::layout::InterfaceLayout = $crate::layout::InterfaceLayout {
                name: $name,
                table: stringify!($table),
                major: $major,
                minor: $minor,
                size: core::mem::size_of::<$table>(),
                docs: &[$($idoc),*],
                functions: &[$(
                    $crate::layout::FunctionLayout {
                        name: stringify!($fname),
                        docs: &[$($fdoc),*],
                        owner: stringify!($($owner)*),
                        params: &[$(
                            $crate::layout::ParamLayout {
                                name: stringify!($pname),
                                ty: stringify!($pty $(< $parg >)?),
                            },
                        )*],
                        result: $crate::macros::opt_str!($( stringify!($rty $(< $rarg >)?) )?),
                        offset: core::mem::offset_of!($table, $fname),
                    },
                )*],
            };
        }

        #[doc = concat!("Hands the definition of `", $name, "` to a code generator: `", stringify!($export), "!(path::to::generator! { args })` expands to `generator! { args interface ", stringify!($table), " { fns } }`.")]
        #[macro_export]
        macro_rules! $export {
            ($d cb:path { $d ($d args:tt)* }) => {
                $d cb! {
                    $d ($d args)*
                    interface $table {
                        $(
                            $(#[doc = $fdoc])*
                            fn $fname ( $( $pname : $pty $(< $parg >)? ),* )
                                $( -> $rty $(< $rarg >)? )?
                                [ $($owner)* ];
                        )*
                    }
                }
            };
        }
    };
}

/// `Some(x)` for one expression, `None` for none.
macro_rules! opt_str {
    () => {
        None
    };
    ($e:expr) => {
        Some($e)
    };
}

pub(crate) use {decl, interface, interface_impl, opt_str};
