//! The generator of the host side of every ABI interface.
//!
//! `hybrid_abi::hybrid_<area>!` hands the definition of an interface to
//! [`host_interface!`], which generates from it:
//!
//! - up to four Rust traits, one per owner annotation: `<Area>Global` (`[global]`, answered by
//!   the server through [`super::Server`]), `<Area>Read` and `<Area>Write` (`[read(x)]` and
//!   `[write(x)]`, answered by the world that owns `x` through [`super::WorldRead`] and
//!   [`super::World`]) and `<Area>Host` (`[host]`, answered by the plugin host itself);
//! - one C function per definition: it catches panics, resolves the calling plugin or checks
//!   the context and the owner of the subject, converts the parameters to Rust types, calls the
//!   trait and hands the result over, recording the error message for `last_error`;
//! - the interface's static table (`TABLE`).
//!
//! Parameter types become Rust types: `Str` a `&str` (refused unless UTF-8), `Bytes` a `&[u8]`,
//! `Text` a [`crate::Text`], `Bool` a `bool`, `In<T>` a `&T`, `Opt<T>` an `Option<&T>`,
//! `InOut<T>` a `&mut T`, `Items<T>` a `&[T]`, `ItemsMut<T>` a `&mut [T]`; every other type is
//! passed as it is. Results: `Str` a `String`, `Bytes` a `Vec<u8>`, `Each<T>` a last parameter
//! `out: &mut dyn FnMut(&T)` that receives one element after another, any other `T` itself.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};

use hybrid_abi::{self as abi, ListSink, Status, status};

use super::{Error, Result};

thread_local! {
    /// The message of this thread's last failed host call ([`abi::HostRoot::last_error`]),
    /// and the report of a call refused inside the running one that waits for its name
    /// ([`report_refusal`]).
    pub(crate) static LAST_ERROR: RefCell<(Status, String, Option<String>)> =
        const { RefCell::new((0, String::new(), None)) };
}

/// Logs `report`, the warning of a call another world's owner refused, once the host function
/// it was made in ends ([`run`]), which names it; one still waiting from before is logged now
/// without a name.
pub(crate) fn report_refusal(report: String) {
    let earlier = LAST_ERROR
        .try_with(|last| last.borrow_mut().2.replace(report))
        .ok()
        .flatten();
    if let Some(earlier) = earlier {
        log::warn!("{earlier}");
    }
}

/// Logs the refusal reported inside the host function `call` ([`report_refusal`]).
fn name_refusal(pending: &mut Option<String>, call: &str) {
    if let Some(report) = pending.take() {
        log::warn!("{report}; call {call}");
    }
}

/// Runs the host function `call`: catches a panic and records the error of a failure.
pub(crate) fn run(call: &str, f: impl FnOnce() -> Result<()>) -> Status {
    let result = if crate::hang_report::reporting() {
        // The threads the call may wait for may be the hanging ones.
        Err(Error::new(
            status::WRONG_OWNER,
            "host functions are refused in a hang report",
        ))
    } else {
        panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
            log::error!("A host function panicked; the call failed");
            Err(Error::new(status::PANICKED, "the host function panicked"))
        })
    };
    match result {
        Ok(()) => {
            // `last_error` answers for the last call: NOT_FOUND after a success.
            LAST_ERROR.with_borrow_mut(|last| {
                last.0 = status::OK;
                name_refusal(&mut last.2, call);
            });
            status::OK
        }
        Err(e) => {
            LAST_ERROR.with_borrow_mut(|last| {
                last.0 = e.code;
                last.1.clear();
                last.1.push_str(e.message());
                name_refusal(&mut last.2, call);
            });
            e.code
        }
    }
}

/// A `Str` parameter.
///
/// # Safety
/// `s` points to `len` readable bytes or `len` is 0.
pub unsafe fn str_arg<'a>(s: abi::Str) -> Result<&'a str> {
    // SAFETY: guaranteed by the caller.
    unsafe { s.to_str() }.ok_or_else(|| Error::invalid("a string is not UTF-8"))
}

/// A `Text` parameter.
///
/// # Safety
/// As [`str_arg`].
pub unsafe fn text_arg<'a>(t: abi::Text) -> Result<crate::Text<'a>> {
    // SAFETY: guaranteed by the caller.
    let s = unsafe { str_arg(t.text) }?;
    match t.format {
        abi::text_format::PLAIN => Ok(crate::Text::Plain(s)),
        abi::text_format::JSON => Ok(crate::Text::Json(s)),
        _ => Err(Error::invalid("unknown text format")),
    }
}

/// An `In<T>` parameter.
///
/// # Safety
/// `p` is null or points to a valid `T`.
pub(crate) unsafe fn in_arg<'a, T>(p: *const T) -> Result<&'a T> {
    // SAFETY: guaranteed by the caller.
    unsafe { p.as_ref() }.ok_or_else(|| Error::invalid("a record pointer is null"))
}

/// An `InOut<T>` parameter.
///
/// # Safety
/// `p` is null or points to a valid `T` nobody else uses during the call.
pub(crate) unsafe fn in_out_arg<'a, T>(p: *mut T) -> Result<&'a mut T> {
    // SAFETY: guaranteed by the caller.
    unsafe { p.as_mut() }.ok_or_else(|| Error::invalid("a record pointer is null"))
}

/// Hands a result to the caller's `out` parameter of type `P`.
pub(crate) trait Deliver<P> {
    /// Writes `self` to `out`.
    fn deliver(self, out: P) -> Result<()>;
}

impl Deliver<*mut abi::StrBuf> for String {
    fn deliver(self, out: *mut abi::StrBuf) -> Result<()> {
        // SAFETY: the plugin passes a valid buffer record or null.
        let out = unsafe { out.as_mut() }.ok_or_else(|| Error::invalid("the output is null"))?;
        out.len = self.len();
        if self.len() > out.cap {
            return Err(Error::new(
                status::BUFFER_TOO_SMALL,
                "the buffer is too small; its len holds the needed size",
            ));
        }
        if !self.is_empty() && !out.ptr.is_null() {
            // SAFETY: the buffer has `cap` writable bytes.
            unsafe { std::ptr::copy_nonoverlapping(self.as_ptr(), out.ptr, self.len()) };
        }
        Ok(())
    }
}

impl Deliver<*const abi::ByteSink> for Vec<u8> {
    fn deliver(self, out: *const abi::ByteSink) -> Result<()> {
        // SAFETY: the plugin passes a valid sink record or null.
        let sink = unsafe { out.as_ref() }.ok_or_else(|| Error::invalid("the output is null"))?;
        crate::lockcheck::assert_free("the calling plugin", "a byte sink");
        // SAFETY: the sink's function takes its own state and the bytes for the call.
        unsafe {
            (sink.write)(
                sink.state,
                abi::Bytes {
                    ptr: self.as_ptr(),
                    len: self.len(),
                },
            );
        };
        Ok(())
    }
}

impl Deliver<*mut abi::Bool> for bool {
    fn deliver(self, out: *mut abi::Bool) -> Result<()> {
        abi::Bool::from(self).deliver(out)
    }
}

impl<T> Deliver<*mut T> for T {
    fn deliver(self, out: *mut T) -> Result<()> {
        if out.is_null() {
            return Err(Error::invalid("the output is null"));
        }
        // SAFETY: non-null; the plugin passes a valid output for the call.
        unsafe { out.write(self) };
        Ok(())
    }
}

/// Runs `f` with a function that pushes elements into the caller's list sink.
pub(crate) fn each<T>(
    out: *const ListSink<T>,
    f: impl FnOnce(&mut dyn FnMut(&T)) -> Result<()>,
) -> Result<()> {
    // SAFETY: the plugin passes a valid sink record or null.
    let sink = unsafe { out.as_ref() }.ok_or_else(|| Error::invalid("the output is null"))?;
    f(&mut |item: &T| {
        crate::lockcheck::assert_free("the calling plugin", "a list sink");
        // SAFETY: the sink's function takes its own state and an element for the call.
        unsafe { (sink.push)(sink.state, std::ptr::from_ref(item)) };
    })
}

/// The Rust type of a parameter type of a definition.
#[doc(hidden)]
#[macro_export]
macro_rules! __hybrid_rust_ty {
    (Str) => { &str };
    (Bytes) => { &[u8] };
    (Text) => { $crate::Text<'_> };
    (Bool) => { bool };
    (In<$t:ident>) => { &$t };
    (Opt<$t:ident>) => { Option<&$t> };
    (InOut<$t:ident>) => { &mut $t };
    (Items<$t:ident>) => { &[$t] };
    (ItemsMut<$t:ident>) => { &mut [$t] };
    ($t:ident) => { $t };
    ($t:ident<$a:ident>) => { $t<$a> };
}

/// The Rust type of a result type of a definition.
#[doc(hidden)]
#[macro_export]
macro_rules! __hybrid_rust_ret {
    (Str) => { String };
    (Bytes) => { Vec<u8> };
    (Bool) => { bool };
    ($t:ident) => { $t };
    ($t:ident<$a:ident>) => { $t<$a> };
}

/// Converts a C parameter to its Rust type (an expression of type `Result<_>`).
macro_rules! conv {
    (Str, $p:ident) => {
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        unsafe { $crate::api::generate::str_arg($p) }
    };
    (Bytes, $p:ident) => {{
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        let value = unsafe { $p.as_slice() };
        Ok::<_, $crate::api::Error>(value)
    }};
    (Text, $p:ident) => {
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        unsafe { $crate::api::generate::text_arg($p) }
    };
    (Bool, $p:ident) => {
        Ok::<_, $crate::api::Error>($p != 0)
    };
    (In<$t:ident>, $p:ident) => {
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        unsafe { $crate::api::generate::in_arg($p) }
    };
    (Opt<$t:ident>, $p:ident) => {{
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        let value = unsafe { $p.as_ref() };
        Ok::<_, $crate::api::Error>(value)
    }};
    (InOut<$t:ident>, $p:ident) => {
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        unsafe { $crate::api::generate::in_out_arg($p) }
    };
    (Items<$t:ident>, $p:ident) => {{
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        let value = unsafe { $p.as_slice() };
        Ok::<_, $crate::api::Error>(value)
    }};
    (ItemsMut<$t:ident>, $p:ident) => {{
        // SAFETY: the plugin's arguments are valid for the call (the contract of the ABI).
        let value = unsafe { $p.as_mut_slice() };
        Ok::<_, $crate::api::Error>(value)
    }};
    ($t:ident, $p:ident) => {
        Ok::<_, $crate::api::Error>($p)
    };
    ($t:ident<$a:ident>, $p:ident) => {
        Ok::<_, $crate::api::Error>($p)
    };
}

/// Generates the host side of an interface (see the module documentation). Invoked as
/// `hybrid_abi::hybrid_<area>!(crate::api::generate::host_interface { names })`.
macro_rules! host_interface {
    (
        global $g:ident, read $r:ident, write $w:ident, host $h:ident;
        interface $table:ident {
            $(
                $(#[doc = $fdoc:literal])*
                fn $fname:ident ( $first:ident : $fty:ident $(, $pname:ident : $pty:ident $(< $parg:ident >)? )* )
                    $( -> $rty:ident $(< $rarg:ident >)? )?
                    [ $($owner:tt)* ];
            )*
        }
    ) => {
        $crate::api::generate::split! {
            [$g $r $w $h] [] [] [] []
            $( { $(#[doc = $fdoc])* fn $fname [$first] ( $( $pname : $pty $(< $parg >)? ),* ) $( -> $rty $(< $rarg >)? )? [ $($owner)* ] } )*
        }

        $(
            $crate::api::generate::shim! {
                [$g $r $w $h] $table $fname [$($owner)*] ( $first $(, $pname : $pty $(< $parg >)? )* ) $( -> $rty $(< $rarg >)? )?
            }
        )*

        /// The interface's table.
        pub(crate) static TABLE: $table = $table {
            size: ::hybrid_abi::size_of::<$table>(),
            major: $table::MAJOR,
            minor: $table::MINOR,
            $( $fname, )*
        };
    };
}

/// Sorts the functions of an interface by owner into its traits.
macro_rules! split {
    (
        $names:tt [$($g:tt)*] [$($r:tt)*] [$($w:tt)*] [$($h:tt)*]
        { $(#[$m:meta])* fn $f:ident $first:tt $args:tt $(-> $rty:ident $(< $rarg:ident >)?)? [global] }
        $($rest:tt)*
    ) => {
        $crate::api::generate::split! { $names [$($g)* { $(#[$m])* fn $f $args $(-> $rty $(< $rarg >)?)? }] [$($r)*] [$($w)*] [$($h)*] $($rest)* }
    };
    (
        $names:tt [$($g:tt)*] [$($r:tt)*] [$($w:tt)*] [$($h:tt)*]
        { $(#[$m:meta])* fn $f:ident $first:tt $args:tt $(-> $rty:ident $(< $rarg:ident >)?)? [read $($s:tt)*] }
        $($rest:tt)*
    ) => {
        $crate::api::generate::split! { $names [$($g)*] [$($r)* { $(#[$m])* fn $f $args $(-> $rty $(< $rarg >)?)? }] [$($w)*] [$($h)*] $($rest)* }
    };
    (
        $names:tt [$($g:tt)*] [$($r:tt)*] [$($w:tt)*] [$($h:tt)*]
        { $(#[$m:meta])* fn $f:ident $first:tt $args:tt $(-> $rty:ident $(< $rarg:ident >)?)? [write $($s:tt)*] }
        $($rest:tt)*
    ) => {
        $crate::api::generate::split! { $names [$($g)*] [$($r)*] [$($w)* { $(#[$m])* fn $f $args $(-> $rty $(< $rarg >)?)? }] [$($h)*] $($rest)* }
    };
    (
        $names:tt [$($g:tt)*] [$($r:tt)*] [$($w:tt)*] [$($h:tt)*]
        { $(#[$m:meta])* fn $f:ident [$first:ident] $args:tt $(-> $rty:ident $(< $rarg:ident >)?)? [host] }
        $($rest:tt)*
    ) => {
        $crate::api::generate::split! { $names [$($g)*] [$($r)*] [$($w)*] [$($h)* { $(#[$m])* fn $f $first $args $(-> $rty $(< $rarg >)?)? }] $($rest)* }
    };
    ([$g:ident $r:ident $w:ident $h:ident] $gf:tt $rf:tt $wf:tt $hf:tt) => {
        $crate::api::generate::traits! {
            /// The functions of this interface the server answers (`[global]`). A function the
            /// server does not implement answers `UNSUPPORTED`.
            pub $g unsupported (&self, caller: &$crate::api::Caller<'_>) $gf
        }
        $crate::api::generate::traits! {
            /// The functions of this interface the owner of their subject answers read-only
            /// (`[read]`). A function the world does not implement answers `UNSUPPORTED`.
            pub $r unsupported (&self) $rf
        }
        $crate::api::generate::traits! {
            /// The functions of this interface the owner of their subject answers (`[write]`).
            /// A function the world does not implement answers
            /// [`Owned::missing_write`](crate::api::Owned::missing_write): `UNSUPPORTED`, or
            /// `WRONG_OWNER` for a view that cannot write (the read-only view events get while a
            /// world ticks).
            pub $w missing_write (&mut self) $wf : $crate::api::Owned
        }
        $crate::api::generate::traits! {
            /// The functions of this interface the plugin host answers itself (`[host]`).
            host $h $hf
        }
    };
}

/// A trait of an interface, none without functions.
macro_rules! traits {
    ($(#[$m:meta])* pub $name:ident $mode:ident $recv:tt [] $(: $sup:path)?) => {};
    ($(#[$m:meta])* host $name:ident []) => {};
    ($(#[$m:meta])* pub $name:ident $mode:ident $recv:tt [$($f:tt)+] $(: $sup:path)?) => {
        $(#[$m])*
        #[allow(clippy::wrong_self_convention, reason = "the function names come from the definition")]
        pub trait $name $(: $sup)? {
            $( $crate::api::generate::method! { $mode $recv $f } )+
        }
    };
    ($(#[$m:meta])* host $name:ident [$($f:tt)+]) => {
        $(#[$m])*
        #[allow(clippy::wrong_self_convention, reason = "the function names come from the definition")]
        pub(crate) trait $name {
            $( $crate::api::generate::host_method! { $f } )+
        }
    };
}

/// A trait method of a definition: `decl` without a body, `unsupported` with a default body
/// that answers `UNSUPPORTED`, `missing_write` with one that answers
/// [`Owned::missing_write`](crate::api::Owned::missing_write).
macro_rules! method {
    (unsupported ($($recv:tt)*) { $(#[$m:meta])* fn $f:ident ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) -> Each<$et:ident> }) => {
        $(#[$m])*
        #[allow(unused_variables, reason = "the default answers without its arguments")]
        fn $f($($recv)*, $($p: $crate::__hybrid_rust_ty!($pt $(< $pa >)?),)* out: &mut dyn FnMut(&$et)) -> $crate::api::Result<()> {
            Err($crate::api::Error::unsupported())
        }
    };
    (unsupported ($($recv:tt)*) { $(#[$m:meta])* fn $f:ident ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) $(-> $rty:ident $(< $rarg:ident >)?)? }) => {
        $(#[$m])*
        #[allow(unused_variables, reason = "the default answers without its arguments")]
        fn $f($($recv)*, $($p: $crate::__hybrid_rust_ty!($pt $(< $pa >)?),)*) -> $crate::api::Result<$crate::__hybrid_ret_or_unit!($($rty $(< $rarg >)?)?)> {
            Err($crate::api::Error::unsupported())
        }
    };
    (decl ($($recv:tt)*) { $(#[$m:meta])* fn $f:ident ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) -> Each<$et:ident> }) => {
        $(#[$m])*
        fn $f($($recv)*, $($p: $crate::__hybrid_rust_ty!($pt $(< $pa >)?),)* out: &mut dyn FnMut(&$et)) -> $crate::api::Result<()>;
    };
    (decl ($($recv:tt)*) { $(#[$m:meta])* fn $f:ident ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) $(-> $rty:ident $(< $rarg:ident >)?)? }) => {
        $(#[$m])*
        fn $f($($recv)*, $($p: $crate::__hybrid_rust_ty!($pt $(< $pa >)?),)*) -> $crate::api::Result<$crate::__hybrid_ret_or_unit!($($rty $(< $rarg >)?)?)>;
    };
    (missing_write $recv:tt { $(#[$m:meta])* fn $f:ident ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) -> Each<$et:ident> }) => {
        $(#[$m])*
        #[allow(unused_variables, reason = "the default answers without its arguments")]
        fn $f(&mut self, $($p: $crate::__hybrid_rust_ty!($pt $(< $pa >)?),)* out: &mut dyn FnMut(&$et)) -> $crate::api::Result<()> {
            Err(self.missing_write())
        }
    };
    (missing_write $recv:tt { $(#[$m:meta])* fn $f:ident ( $($p:ident : $pt:ident $(< $pa:ident >)?),* ) $(-> $rty:ident $(< $rarg:ident >)?)? }) => {
        $(#[$m])*
        #[allow(unused_variables, reason = "the default answers without its arguments")]
        fn $f(&mut self, $($p: $crate::__hybrid_rust_ty!($pt $(< $pa >)?),)*) -> $crate::api::Result<$crate::__hybrid_ret_or_unit!($($rty $(< $rarg >)?)?)> {
            Err(self.missing_write())
        }
    };
}

/// A method of a host trait: the receiver is the call ([`crate::api::HostCall`]); a function
/// whose first parameter is a context gets it as `ctx`.
macro_rules! host_method {
    ({ $(#[$m:meta])* fn $f:ident plugin $($rest:tt)* }) => {
        $crate::api::generate::method! { decl (&self) { $(#[$m])* fn $f $($rest)* } }
    };
    ({ $(#[$m:meta])* fn $f:ident ctx $($rest:tt)* }) => {
        $crate::api::generate::method! { decl (&self, ctx: &mut $crate::context::CallCtx<'_, '_>) { $(#[$m])* fn $f $($rest)* } }
    };
}

/// The Rust result type, `()` for none.
#[doc(hidden)]
#[macro_export]
macro_rules! __hybrid_ret_or_unit {
    () => { () };
    ($($t:tt)+) => { $crate::__hybrid_rust_ret!($($t)+) };
}

/// The C function of a definition.
macro_rules! shim {
    (
        [$g:ident $r:ident $w:ident $h:ident] $table:ident $f:ident [$($owner:tt)*]
        ( $first:ident $(, $p:ident : $pt:ident $(< $pa:ident >)? )* ) $(-> $rty:ident $(< $rarg:ident >)?)?
    ) => {
        #[allow(clippy::too_many_arguments, reason = "the C signature of the definition")]
        unsafe extern "C" fn $f(
            $first: $crate::api::generate::first_ty!([$($owner)*] $first),
            $($p: $pt $(< $pa >)?,)*
            $(out: hybrid_abi::OutParam<$rty $(< $rarg >)?>,)?
        ) -> hybrid_abi::Status {
            /// Whether the call may change what a session replay compares.
            #[allow(dead_code, reason = "only `[global]` and `[host]` functions read it")]
            const CHANGES: bool = $crate::api::effects::changes(stringify!($table), stringify!($f));
            $crate::api::generate::run(concat!(stringify!($table), ".", stringify!($f)), || {
                $(
                    #[allow(unused_unsafe, reason = "only some conversions read pointers")]
                    // SAFETY: the plugin's arguments are valid for the call.
                    let $p = $crate::api::generate::conv!($pt $(< $pa >)?, $p)?;
                )*
                $crate::api::generate::shim!(@owner [$g $r $w $h] [$($owner)*] $first out $f ($($p),*) [$($rty $(< $rarg >)?)?] { $([$pt $(< $pa >)?])* })
            })
        }
    };

    (@owner [$g:ident $r:ident $w:ident $h:ident] [global] $first:ident $out:ident $f:ident $args:tt $ret:tt $types:tt) => {
        $crate::api::global($first, CHANGES, |server, caller| {
            $crate::api::generate::shim!(@call [<dyn $crate::api::Server as $g>::$f] (server, caller) $out $args $ret)
        })
    };
    (@owner [$g:ident $r:ident EntitiesWrite $h:ident] [write ($s:ident)] $first:ident $out:ident set ($entity:ident,$prop:ident,$value:ident) [] $types:tt) => {
        $crate::api::entities::set_property($first, $entity, $prop, $value)
    };
    (@owner [$g:ident $r:ident EntitiesWrite $h:ident] [write ($s:ident)] $first:ident $out:ident spawn ($world:ident,$spec:ident) $ret:tt $types:tt) => {
        $crate::api::entities::spawn_or_draft($first, $world, $spec)
            .and_then(|uuid| $crate::api::generate::Deliver::deliver(uuid, $out))
    };
    (@owner [$g:ident $r:ident EntitiesWrite $h:ident] [write ($s:ident)] $first:ident $out:ident spawn_prepared ($world:ident,$draft:ident,$spec:ident) $ret:tt $types:tt) => {
        $crate::api::entities::spawn_prepared_or_draft($first, $world, $draft, $spec)
            .and_then(|uuid| $crate::api::generate::Deliver::deliver(uuid, $out))
    };
    (@owner [$g:ident $r:ident EntitiesWrite $h:ident] [write ($s:ident)] $first:ident $out:ident drop_slot ($player:ident,$slot:ident,$expected:ident,$count:ident,$spec:ident) $ret:tt $types:tt) => {
        $crate::api::entities::drop_slot_or_draft($first, $player, $slot, $expected, $count, $spec)
            .and_then(|uuid| $crate::api::generate::Deliver::deliver(uuid, $out))
    };
    (@owner [$g:ident $r:ident AiWrite $h:ident] [write ($s:ident)] $first:ident $out:ident spawn_npc ($world:ident,$spec:ident) $ret:tt $types:tt) => {
        $crate::api::ai::spawn_npc_or_draft($first, $world, $spec)
            .and_then(|uuid| $crate::api::generate::Deliver::deliver(uuid, $out))
    };
    (@owner [$g:ident $r:ident BlocksWrite $h:ident] [write ($sw:ident, $sp:ident)] $first:ident $out:ident dispense ($world:ident,$pos:ident) $ret:tt $types:tt) => {
        $crate::api::blocks::dispense_or_queue($first, $world, $pos)
            .and_then(|dispenses| $crate::api::generate::Deliver::deliver(dispenses, $out))
    };
    (@owner [$g:ident $r:ident WorldsWrite $h:ident] [write ($s:ident)] $first:ident $out:ident strike_lightning ($world:ident,$pos:ident,$flags:ident) $ret:tt $types:tt) => {
        $crate::api::worlds::strike_lightning_or_draft($first, $world, $pos, $flags)
            .and_then(|bolt| $crate::api::generate::Deliver::deliver(bolt, $out))
    };
    (@owner [$g:ident $r:ident BlocksWrite $h:ident] [write ($sw:ident, $sp:ident)] $first:ident $out:ident destroy ($world:ident,$pos:ident,$tool:ident,$breaker:ident,$flags:ident) $ret:tt $types:tt) => {
        $crate::api::blocks::destroy_or_queue($first, $world, $pos, $tool, $breaker, $flags)
            .and_then(|changed| $crate::api::generate::Deliver::deliver(changed, $out))
    };
    (@owner [$g:ident $r:ident BlocksWrite $h:ident] [write ($sw:ident, $sp:ident)] $first:ident $out:ident set ($world:ident,$pos:ident,$state:ident,$mode:ident) $ret:tt $types:tt) => {
        $crate::api::blocks::set_or_queue($first, $world, $pos, $state, $mode)
            .and_then(|changed| $crate::api::generate::Deliver::deliver(changed, $out))
    };
    // A biome search runs on the world's published generator, without the world, when it can.
    (@owner [$g:ident WorldsRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident locate_biome ($world:ident,$search:ident) $ret:tt $types:tt) => {
        $crate::api::read_published_first($first, $crate::api::Subject::from($s), |world| {
            $crate::api::generate::shim!(@call [<dyn $crate::api::WorldRead as WorldsRead>::locate_biome] (world) $out ($world, $search) $ret)
        })
    };
    // A chunk load from a thread without a world waits for the chunk without the world first.
    (@owner [$g:ident $r:ident ChunksWrite $h:ident] [write ($s:ident)] $first:ident $out:ident load ($world:ident,$x:ident,$z:ident) [] $types:tt) => {{
        $crate::api::chunks::await_off_owner($first, $world, $x, $z);
        $crate::api::generate::shim!(@write_or_queue ChunksWrite ($s) $first load ($world, $x, $z) $types)
    }};
    (@owner [$g:ident EntitiesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident get ($entity:ident,$prop:ident) $ret:tt $types:tt) => {
        $crate::api::generate::shim!(@overlaid $first $out (entity_prop $entity, $prop) EntitiesRead ($s) get ($entity, $prop) $ret)
    };
    (@owner [$g:ident EntitiesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident location ($entity:ident) $ret:tt $types:tt) => {
        $crate::api::generate::shim!(@overlaid $first $out (entity_location $entity) EntitiesRead ($s) location ($entity) $ret)
    };
    (@owner [$g:ident EntitiesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident velocity ($entity:ident) $ret:tt $types:tt) => {
        $crate::api::generate::shim!(@overlaid $first $out (entity_velocity $entity) EntitiesRead ($s) velocity ($entity) $ret)
    };
    (@owner [$g:ident BlocksRead $w:ident $h:ident] [read ($sw:ident, $sp:ident)] $first:ident $out:ident get ($world:ident,$pos:ident) $ret:tt $types:tt) => {
        $crate::api::generate::shim!(@overlaid $first $out (block $world, $pos) BlocksRead ($sw, $sp) get ($world, $pos) $ret)
    };
    (@owner [$g:ident InventoriesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident slot ($holder:ident,$slot:ident) $ret:tt $types:tt) => {
        $crate::api::generate::shim!(@overlaid $first $out (slot $holder, $slot) InventoriesRead ($s) slot ($holder, $slot) $ret)
    };
    (@owner [$g:ident EntitiesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident data ($entity:ident,$key:ident) $ret:tt $types:tt) => {{
        let aspect = $crate::api::write_behind::Aspect::Data($entity.to_u128(), $key.to_owned());
        $crate::api::generate::each($out, |sink| {
            match $crate::api::write_behind::overlay::data($first, $crate::api::Subject::Entity($entity), &aspect, sink) {
                Some(result) => result,
                None => $crate::api::read($first, $crate::api::Subject::Entity($entity), |world| {
                    <dyn $crate::api::WorldRead as EntitiesRead>::data(world, $entity, $key, sink)
                }),
            }
        })
    }};
    (@owner [$g:ident BlocksRead $w:ident $h:ident] [read ($sw:ident, $sp:ident)] $first:ident $out:ident data ($world:ident,$pos:ident,$key:ident) $ret:tt $types:tt) => {{
        let aspect = $crate::api::write_behind::Aspect::BlockData(($pos.x, $pos.y, $pos.z), $key.to_owned());
        $crate::api::generate::each($out, |sink| {
            match $crate::api::write_behind::overlay::data($first, $crate::api::Subject::Block($world, $pos), &aspect, sink) {
                Some(result) => result,
                None => $crate::api::read($first, $crate::api::Subject::Block($world, $pos), |world| {
                    <dyn $crate::api::WorldRead as BlocksRead>::data(world, $world, $pos, $key, sink)
                }),
            }
        })
    }};
    (@owner [$g:ident InventoriesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident slots ($holder:ident,$first_slot:ident,$slots:ident) [] $types:tt) => {
        $crate::api::read_inventory($first, $crate::api::Subject::from($holder), |world| {
            <dyn $crate::api::WorldRead as InventoriesRead>::slots(world, $holder, $first_slot, &mut *$slots)
        })
        .and_then(|()| $crate::api::write_behind::overlay::patch_slots($first, $holder, $first_slot, $slots))
    };
    (@owner [$g:ident InventoriesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident slot_contents ($holder:ident,$first_slot:ident,$slots:ident) [] $types:tt) => {
        $crate::api::read_inventory($first, $crate::api::Subject::from($holder), |world| {
            <dyn $crate::api::WorldRead as InventoriesRead>::slot_contents(world, $holder, $first_slot, &mut *$slots)
        })
        .and_then(|()| $crate::api::write_behind::overlay::patch_contents($first, $holder, $first_slot, $slots))
    };
    (@owner [$g:ident InventoriesRead $w:ident $h:ident] [read ($s:ident)] $first:ident $out:ident player_stamps ($player:ident,$stamps:ident) [] $types:tt) => {
        $crate::api::read_inventory($first, $crate::api::Subject::Entity($player), |world| {
            <dyn $crate::api::WorldRead as InventoriesRead>::player_stamps(world, $player, &mut *$stamps)
        })
        .and_then(|()| $crate::api::write_behind::overlay::patch_stamps($first, $player, $stamps))
    };
    // The reads of an inventory, which a view lending only that inventory answers too.
    (@read InventoriesRead) => { $crate::api::read_inventory };
    (@read $r:ident) => { $crate::api::read };
    // [`shim!`]'s `@read` with the context taken.
    (@read_in InventoriesRead) => { $crate::api::read_inventory_in };
    (@read_in $r:ident) => { $crate::api::read_in };
    // The queued writes and the world answer inside one use of the context: taking it is the
    // larger part of a small read.
    (@overlaid $first:ident $out:ident ($seen:ident $($arg:ident),+) $r:ident ($($s:ident),+) $f:ident $args:tt $ret:tt) => {
        $crate::api::with_context($first, |ctx| {
            match $crate::api::write_behind::overlay::$seen(ctx, $($arg),+) {
                Some(result) => result.and_then(|value| $crate::api::generate::Deliver::deliver(value, $out)),
                None => $crate::api::generate::shim!(@read_in $r)(ctx, &$crate::api::Subject::from(($($s),+)), |world| {
                    $crate::api::generate::shim!(@call [<dyn $crate::api::WorldRead as $r>::$f] (world) $out $args $ret)
                }),
            }
        })
    };
    // Writes whose answer the Bukkit layer does not read (their Bukkit methods are void):
    // queued, they answer `true` (the call is taken).
    (@owner [$g:ident $r:ident EntitiesWrite $h:ident] [write ($($s:ident),+)] $first:ident $out:ident damage $args:tt [Bool] $types:tt) => {
        $crate::api::generate::shim!(@taken EntitiesWrite ($($s),+) $first $out damage $args $types)
    };
    (@owner [$g:ident $r:ident AiWrite $h:ident] [write ($($s:ident),+)] $first:ident $out:ident attack $args:tt [Bool] $types:tt) => {
        $crate::api::generate::shim!(@taken AiWrite ($($s),+) $first $out attack $args $types)
    };
    (@owner [$g:ident $r:ident RaidsWrite $h:ident] [write ($($s:ident),+)] $first:ident $out:ident set_bad_omen $args:tt [Bool] $types:tt) => {
        $crate::api::generate::shim!(@taken RaidsWrite ($($s),+) $first $out set_bad_omen $args $types)
    };
    (@owner [$g:ident $r:ident BlocksWrite $h:ident] [write ($($s:ident),+)] $first:ident $out:ident stop_jukebox $args:tt [Bool] $types:tt) => {
        $crate::api::generate::shim!(@taken BlocksWrite ($($s),+) $first $out stop_jukebox $args $types)
    };
    (@owner [$g:ident $r:ident BlocksWrite $h:ident] [write ($($s:ident),+)] $first:ident $out:ident add_bee $args:tt [Bool] $types:tt) => {
        $crate::api::generate::shim!(@taken BlocksWrite ($($s),+) $first $out add_bee $args $types)
    };
    (@taken $w:ident ($($s:ident),+) $first:ident $out:ident $f:ident ($($p:ident),*) { $([$($ty:tt)*])* }) => {
        $crate::api::write_or_queue(
            $first,
            $crate::api::Subject::from(($($s),+)),
            |world| <dyn $crate::api::World as $w>::$f(world, $($p),*),
            |args, _| {
                let _ = &args;
                $( let $p = $crate::api::write_behind::keep::keep!(args, [$($ty)*], $p)?; )*
                let write: $crate::api::write_behind::QueuedWrite = Box::new(move |world: &mut dyn $crate::api::World| {
                    <dyn $crate::api::World as $w>::$f(world, $($crate::api::write_behind::keep::lend!([$($ty)*], $p)),*).map(drop)
                });
                Ok((true, (None, Vec::new(), write)))
            },
            |answer| $crate::api::generate::Deliver::deliver(answer, $out),
        )
    };
    (@owner [$g:ident $r:ident $w:ident $h:ident] [write ($($s:ident),+)] $first:ident $out:ident $f:ident ($($p:ident),*) [] $types:tt) => {
        $crate::api::generate::shim!(@write_or_queue $w ($($s),+) $first $f ($($p),*) $types)
    };
    (@write_or_queue $w:ident ($($s:ident),+) $first:ident $f:ident ($($p:ident),*) { $([$($ty:tt)*])* }) => {
        $crate::api::write_or_queue(
            $first,
            $crate::api::Subject::from(($($s),+)),
            |world| <dyn $crate::api::World as $w>::$f(world, $($p),*),
            |args, _| {
                let _ = &args;
                let seen = $crate::api::write_behind::overlay::seen!(args, $w $f ($($p),*))?;
                let take = $crate::api::write_behind::take!($w $f ($($p),*));
                $( let $p = $crate::api::write_behind::keep::keep!(args, [$($ty)*], $p)?; )*
                // A write with an `InOut` record is never queued (`keep!` refuses it).
                #[allow(unreachable_code, reason = "a write with an `InOut` record is not queued")]
                let write: $crate::api::write_behind::QueuedWrite = Box::new(move |world: &mut dyn $crate::api::World| {
                    <dyn $crate::api::World as $w>::$f(world, $($crate::api::write_behind::keep::lend!([$($ty)*], $p)),*)
                });
                Ok(((), (take, seen, write)))
            },
            Ok,
        )
    };
    (@owner [$g:ident $r:ident $w:ident $h:ident] [read ($($s:ident),+)] $first:ident $out:ident $f:ident $args:tt $ret:tt $types:tt) => {
        $crate::api::generate::shim!(@read $r)($first, $crate::api::Subject::from(($($s),+)), |world| {
            $crate::api::generate::shim!(@call [<dyn $crate::api::WorldRead as $r>::$f] (world) $out $args $ret)
        })
    };
    (@owner [$g:ident $r:ident $w:ident $h:ident] [write ($($s:ident),+)] $first:ident $out:ident $f:ident $args:tt $ret:tt $types:tt) => {
        $crate::api::write($first, $crate::api::Subject::from(($($s),+)), |world| {
            $crate::api::generate::shim!(@call [<dyn $crate::api::World as $w>::$f] (world) $out $args $ret)
        })
    };
    (@owner [$g:ident $r:ident $w:ident $h:ident] [host] $first:ident $out:ident $f:ident $args:tt $ret:tt $types:tt) => {
        $crate::api::generate::shim!(@host $h $first $first $out $f $args $ret)
    };
    (@host $h:ident plugin $first:ident $out:ident $f:ident $args:tt $ret:tt) => {
        $crate::api::host($first, CHANGES, |call| {
            $crate::api::generate::shim!(@call [<$crate::api::HostCall<'_> as $h>::$f] (call) $out $args $ret)
        })
    };
    (@host $h:ident ctx $first:ident $out:ident $f:ident $args:tt $ret:tt) => {
        $crate::api::host_ctx($first, CHANGES, |call, ctx| {
            $crate::api::generate::shim!(@call [<$crate::api::HostCall<'_> as $h>::$f] (call, ctx) $out $args $ret)
        })
    };

    (@call [$($callee:tt)*] ($($pre:ident),*) $out:ident ($($p:ident),*) []) => {
        $($callee)*($($pre,)* $($p,)*)
    };
    (@call [$($callee:tt)*] ($($pre:ident),*) $out:ident ($($p:ident),*) [Each<$et:ident>]) => {
        $crate::api::generate::each($out, |sink| $($callee)*($($pre,)* $($p,)* sink))
    };
    (@call [$($callee:tt)*] ($($pre:ident),*) $out:ident ($($p:ident),*) [$($rty:tt)+]) => {
        $($callee)*($($pre,)* $($p,)*).and_then(|value| $crate::api::generate::Deliver::deliver(value, $out))
    };
}

/// The C type of the first parameter: the calling plugin or the callback's context.
macro_rules! first_ty {
    ([global] $first:ident) => {
        hybrid_abi::PluginId
    };
    ([host] plugin) => {
        hybrid_abi::PluginId
    };
    ([host] ctx) => {
        hybrid_abi::Ctx
    };
    ([$($owner:tt)*] $first:ident) => {
        hybrid_abi::Ctx
    };
}

pub(crate) use {conv, first_ty, host_interface, host_method, method, shim, split, traits};
