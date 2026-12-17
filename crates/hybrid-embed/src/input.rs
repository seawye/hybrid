//! Private views used only under the foreign caller's validity and exclusivity contract.
use super::{Result, invalid};
use hybrid_abi::{Items, Str, embed::KeyValue};
use hybrid_protocol::types::Property;

pub(super) fn boolean(value: u32) -> Result<bool> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(invalid()),
    }
}
pub(super) fn text(s: &Str, limit: usize) -> Result<&str> {
    if s.len > limit || (s.len != 0 && s.ptr.is_null()) {
        return Err(invalid());
    }
    // SAFETY: the host lends these bytes for this call. No borrowed text escapes.
    unsafe { s.to_str() }
        .filter(|v| !v.contains('\0'))
        .ok_or_else(invalid)
}

/// Read the frozen v1 prefix only, never form a reference to unknown trailing bytes.
pub(super) fn record<T: Copy>(ptr: *const T) -> Result<T> {
    if ptr.is_null() || !ptr.is_aligned() {
        return Err(invalid());
    }
    // SAFETY: all input records begin with an initialized size and the caller promises
    // that many readable bytes. T is a v1 record, including only valid C field values.
    unsafe {
        if (ptr.cast::<u32>().read() as usize) < size_of::<T>() {
            return Err(invalid());
        }
        Ok(ptr.read())
    }
}
pub(super) fn properties(items: Items<KeyValue>) -> Result<Vec<Property>> {
    if items.len > 64 {
        return Err(invalid());
    }
    let mut p = items.ptr;
    let mut values = Vec::with_capacity(items.len);
    for _ in 0..items.len {
        let item = record(p)?;
        let name = text(&item.key, 256)?;
        if name.is_empty() {
            return Err(invalid());
        }
        let signature = text(&item.signature, 32767)?;
        values.push(Property {
            name: name.into(),
            value: text(&item.value, 32767)?.into(),
            signature: (!signature.is_empty()).then(|| signature.into()),
        });
        p = p.wrapping_byte_add(item.size as usize);
    }
    Ok(values)
}

pub(super) struct Output<T>(*mut T);
pub(super) fn output<T>(p: *mut T) -> Result<Output<T>> {
    if p.is_null() || !p.is_aligned() {
        Err(invalid())
    } else {
        Ok(Output(p))
    }
}
impl<T> Output<T> {
    pub(super) fn put(&self, value: T) {
        // SAFETY: this is a caller-provided, exclusive out parameter for one scalar.
        unsafe {
            self.0.write(value);
        }
    }
}
