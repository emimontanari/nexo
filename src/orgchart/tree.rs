//! Walking the forest of the organigrama (R2-006 of the T5 review): what
//! the layout and the view both ask of it, in one place, so neither module
//! depends on the other for it.

use std::collections::HashSet;

use uuid::Uuid;

use super::{node_visible, OrgNode};

/// The node of `id` in `forest`.
pub fn find(forest: &[OrgNode], id: Uuid) -> Option<&OrgNode> {
    forest.iter().find_map(|node| {
        if node.id == id {
            Some(node)
        } else {
            find(&node.children, id)
        }
    })
}

/// The managers above `id`, from the top down, when `id` is in the chart
/// and shows under `filter`; `None` otherwise.
pub fn chain_to(forest: &[OrgNode], id: Uuid, filter: Option<Uuid>) -> Option<Vec<Uuid>> {
    fn walk(node: &OrgNode, id: Uuid, filter: Option<Uuid>, path: &mut Vec<Uuid>) -> bool {
        if !node_visible(node, filter) {
            return false;
        }
        if node.id == id {
            return true;
        }
        path.push(node.id);
        if node
            .children
            .iter()
            .any(|child| walk(child, id, filter, path))
        {
            return true;
        }
        path.pop();
        false
    }
    forest.iter().find_map(|root| {
        let mut path = Vec::new();
        walk(root, id, filter, &mut path).then_some(path)
    })
}

/// The managers above every one of `ids`: what opening their chains opens.
pub fn chains(forest: &[OrgNode], ids: &[Uuid], filter: Option<Uuid>) -> HashSet<Uuid> {
    ids.iter()
        .filter_map(|id| chain_to(forest, *id, filter))
        .flatten()
        .collect()
}
