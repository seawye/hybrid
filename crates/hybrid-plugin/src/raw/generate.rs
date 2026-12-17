//! The generator of the raw layer: `hybrid_abi::hybrid_<area>!` hands each interface's
//! definition to [`sdk_interface!`], which makes one Rust function per C function.
//!
//! Parameter types become Rust types: `Str` a `&str`, `Bytes` a `&[u8]`, `Text` a
//! [`&Text`](crate::Text), `Bool` a `bool`, `In<T>` a `&T`, `Opt<T>` an `Option<&T>`,
//! `InOut<T>` a `&mut T`, `Items<T>` a `&[T]`, `ItemsMut<T>` a `&mut [T]`, `Ctx` a
//! [`&Ctx`](crate::Ctx); every other type stays. The calling plugin's id is filled in. Results:
//! `Str` a `String`, `Bytes` a `Vec<u8>`, `Bool` a `bool`, `Each<T>` a last parameter
//! `out: &mut dyn FnMut(&T)` that receives one element after another, any other `T` itself.
//! `Ptr` a [`RawPtr`](crate::raw::RawPtr). A failed call is an [`Error`](crate::Error) with
//! the host's message.

/// The Rust type of a parameter type.
macro_rules! sdk_ty {
    (Str) => { &str };
    (Bytes) => { &[u8] };
    (Text) => { &$crate::Text };
    (Bool) => { bool };
    (Ctx) => { &$crate::Ctx<'_> };
    (Ptr) => { $crate::raw::RawPtr };
    (In<$t:ident>) => { &$t };
    (Opt<$t:ident>) => { Option<&$t> };
    (InOut<$t:ident>) => { &mut $t };
    (Items<$t:ident>) => { &[$t] };
    (ItemsMut<$t:ident>) => { &mut [$t] };
    ($t:ident) => { $t };
    ($t:ident<$a:ident>) => { $t<$a> };
}

/// The C value of a Rust parameter.
macro_rules! sdk_conv {
    (Str, $p:ident) => {
        hybrid_abi::Str::new($p)
    };
    (Bytes, $p:ident) => {
        hybrid_abi::Bytes::new($p)
    };
    (Text, $p:ident) => {
        $p.raw()
    };
    (Bool, $p:ident) => {
        hybrid_abi::Bool::from($p)
    };
    (Ctx, $p:ident) => {
        $p.raw()
    };
    (Ptr, $p:ident) => {
        $p.get()
    };
    (In<$t:ident>, $p:ident) => {
        core::ptr::from_ref($p)
    };
    (Opt<$t:ident>, $p:ident) => {
        $p.map_or(core::ptr::null(), core::ptr::from_ref)
    };
    (InOut<$t:ident>, $p:ident) => {
        core::ptr::from_mut($p)
    };
    (Items<$t:ident>, $p:ident) => {
        hybrid_abi::Items::new($p)
    };
    (ItemsMut<$t:ident>, $p:ident) => {
        hybrid_abi::ItemsMut {
            ptr: $p.as_mut_ptr(),
            len: $p.len(),
        }
    };
    ($t:ident, $p:ident) => {
        $p
    };
    ($t:ident<$a:ident>, $p:ident) => {
        $p
    };
}

/// The Rust type of a result type.
macro_rules! sdk_ret {
    (Str) => { String };
    (Bytes) => { Vec<u8> };
    (Bool) => { bool };
    ($t:ident) => { $t };
}

/// Calls with an `out` parameter and reads the result.
macro_rules! sdk_receive {
    (Str, $call:expr) => {
        $crate::raw::read_string($call)
    };
    (Bytes, $call:expr) => {
        $crate::raw::read_bytes($call)
    };
    (Bool, $call:expr) => {
        $crate::raw::read_bool($call)
    };
    ($t:ident, $call:expr) => {
        $crate::raw::read_value::<$t>($call)
    };
}

/// Generates the raw functions of an interface (see the module documentation).
macro_rules! sdk_interface {
    (
        $field:ident;
        interface $table:ident {
            $(
                $(#[doc = $fdoc:literal])*
                fn $fname:ident ( $first:ident : $fty:ident $(, $p:ident : $pt:ident $(< $pa:ident >)? )* )
                    $( -> $rty:ident $(< $rarg:ident >)? )?
                    [ $($owner:tt)* ];
            )*
        }
    ) => {
        $(
            $crate::raw::generate::sdk_function! {
                $field [$(#[doc = $fdoc])*] $fname $first ( $( $p : $pt $(< $pa >)? ),* ) [$( $rty $(< $rarg >)? )?]
            }
        )*
    };
}

/// One raw function.
macro_rules! sdk_function {
    // The calling plugin as first parameter.
    ($field:ident [$($m:tt)*] $f:ident plugin ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) []) => {
        $($m)*
        #[allow(clippy::too_many_arguments, reason = "the C signature of the definition")]
        pub fn $f($($p: $crate::raw::generate::sdk_ty!($pt $(< $pa >)?),)*) -> $crate::Result<()> {
            let host = $crate::raw::host()?;
            let table = $crate::raw::Table::get(host.tables.$field)?;
            // SAFETY: the table is the host's; every argument is valid for the call.
            $crate::error::check(unsafe { (table.$f)(host.id, $($crate::raw::generate::sdk_conv!($pt $(< $pa >)?, $p),)*) })
        }
    };
    ($field:ident [$($m:tt)*] $f:ident plugin ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) [Each<$et:ident>]) => {
        $($m)*
        #[allow(clippy::too_many_arguments, reason = "the C signature of the definition")]
        pub fn $f($($p: $crate::raw::generate::sdk_ty!($pt $(< $pa >)?),)* out: &mut dyn FnMut(&$et)) -> $crate::Result<()> {
            let host = $crate::raw::host()?;
            let table = $crate::raw::Table::get(host.tables.$field)?;
            // SAFETY: the table is the host's; every argument is valid for the call.
            $crate::raw::each(out, |sink| unsafe { (table.$f)(host.id, $($crate::raw::generate::sdk_conv!($pt $(< $pa >)?, $p),)* sink) })
        }
    };
    ($field:ident [$($m:tt)*] $f:ident plugin ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) [$rt:ident]) => {
        $($m)*
        #[allow(clippy::too_many_arguments, reason = "the C signature of the definition")]
        pub fn $f($($p: $crate::raw::generate::sdk_ty!($pt $(< $pa >)?),)*) -> $crate::Result<$crate::raw::generate::sdk_ret!($rt)> {
            let host = $crate::raw::host()?;
            let table = $crate::raw::Table::get(host.tables.$field)?;
            // SAFETY: the table is the host's; every argument is valid for the call.
            $crate::raw::generate::sdk_receive!($rt, |out| unsafe { (table.$f)(host.id, $($crate::raw::generate::sdk_conv!($pt $(< $pa >)?, $p),)* out) })
        }
    };
    // The callback's context as first parameter.
    ($field:ident [$($m:tt)*] $f:ident ctx ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) []) => {
        $($m)*
        #[allow(clippy::too_many_arguments, reason = "the C signature of the definition")]
        pub fn $f(ctx: &$crate::Ctx<'_>, $($p: $crate::raw::generate::sdk_ty!($pt $(< $pa >)?),)*) -> $crate::Result<()> {
            let host = $crate::raw::host()?;
            let table = $crate::raw::Table::get(host.tables.$field)?;
            // SAFETY: the table is the host's; every argument is valid for the call.
            $crate::error::check(unsafe { (table.$f)(ctx.raw(), $($crate::raw::generate::sdk_conv!($pt $(< $pa >)?, $p),)*) })
        }
    };
    ($field:ident [$($m:tt)*] $f:ident ctx ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) [Each<$et:ident>]) => {
        $($m)*
        #[allow(clippy::too_many_arguments, reason = "the C signature of the definition")]
        pub fn $f(ctx: &$crate::Ctx<'_>, $($p: $crate::raw::generate::sdk_ty!($pt $(< $pa >)?),)* out: &mut dyn FnMut(&$et)) -> $crate::Result<()> {
            let host = $crate::raw::host()?;
            let table = $crate::raw::Table::get(host.tables.$field)?;
            // SAFETY: the table is the host's; every argument is valid for the call.
            $crate::raw::each(out, |sink| unsafe { (table.$f)(ctx.raw(), $($crate::raw::generate::sdk_conv!($pt $(< $pa >)?, $p),)* sink) })
        }
    };
    ($field:ident [$($m:tt)*] $f:ident ctx ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) [$rt:ident]) => {
        $($m)*
        #[allow(clippy::too_many_arguments, reason = "the C signature of the definition")]
        pub fn $f(ctx: &$crate::Ctx<'_>, $($p: $crate::raw::generate::sdk_ty!($pt $(< $pa >)?),)*) -> $crate::Result<$crate::raw::generate::sdk_ret!($rt)> {
            let host = $crate::raw::host()?;
            let table = $crate::raw::Table::get(host.tables.$field)?;
            // SAFETY: the table is the host's; every argument is valid for the call.
            $crate::raw::generate::sdk_receive!($rt, |out| unsafe { (table.$f)(ctx.raw(), $($crate::raw::generate::sdk_conv!($pt $(< $pa >)?, $p),)* out) })
        }
    };
}

pub(crate) use {sdk_conv, sdk_function, sdk_interface, sdk_receive, sdk_ret, sdk_ty};
