//! The `minecraft:banner_pattern` registry and its tags.

/// The `minecraft:banner_pattern` registry: names in id order and tags.
#[derive(Clone, Debug, Default)]
pub struct BannerPatterns {
    /// Names by id.
    pub names: Vec<String>,
    /// Tag id (without `#`) → pattern ids in tag order.
    pub tags: std::collections::HashMap<String, Vec<u32>>,
}
