//! `Component.compact()` as Adventure does it after parsing `MiniMessage`.

use super::component::{Component, Content, Style};

fn text(c: &Component) -> Option<&str> {
    match &c.content {
        Content::Text(t) => Some(t),
        _ => None,
    }
}

fn is_empty_text(c: &Component) -> bool {
    text(c).is_some_and(str::is_empty)
}

/// `joinText`: the first's style and text followed by the second's text, the second's children.
fn join(one: &Component, two: Component) -> Component {
    let mut joined = Component::text(format!(
        "{}{}",
        text(one).unwrap_or_default(),
        text(&two).unwrap_or_default()
    ));
    joined.style = one.style.clone();
    joined.children = two.children;
    joined
}

/// `ComponentCompaction.compact`: drops style a child repeats from its parent, empty texts, and
/// joins neighbouring texts of the same style.
pub(crate) fn compact(c: &Component, parent: Option<&Style>) -> Component {
    let mut optimized = Component {
        content: c.content.clone(),
        style: match parent {
            Some(p) => c.style.unmerged(p),
            None => c.style.clone(),
        },
        children: Vec::new(),
    };
    if c.children.is_empty() {
        return optimized;
    }
    if let [only] = c.children.as_slice()
        && is_empty_text(&optimized)
    {
        let mut child = only.clone();
        child.style = child.style.merged(&optimized.style);
        return compact(&child, None);
    }
    let child_parent = match parent {
        Some(p) => optimized.style.merged(p),
        None => optimized.style.clone(),
    };
    let mut children: Vec<Component> = Vec::with_capacity(c.children.len());
    for child in &c.children {
        let child = compact(child, Some(&child_parent));
        if child.children.is_empty() && is_empty_text(&child) {
            continue;
        }
        children.push(child);
    }
    if text(&optimized).is_some() {
        while let Some(first) = children.first() {
            if text(first).is_none() || first.style.merged(&child_parent) != child_parent {
                break;
            }
            let first = children.remove(0);
            let grandchildren = first.children.clone();
            optimized = join(&optimized, first);
            optimized.children.clear();
            children.splice(0..0, grandchildren);
        }
    }
    let mut i = 0;
    while i + 1 < children.len() {
        let mergeable = match (children.get(i), children.get(i + 1)) {
            (Some(child), Some(neighbor)) => {
                child.children.is_empty()
                    && text(child).is_some()
                    && text(neighbor).is_some()
                    && child.style.merged(&child_parent) == neighbor.style.merged(&child_parent)
            }
            _ => false,
        };
        if mergeable {
            let neighbor = children.remove(i + 1);
            if let Some(child) = children.get_mut(i) {
                *child = join(child, neighbor);
            }
            continue;
        }
        i += 1;
    }
    optimized.children = children;
    optimized
}
