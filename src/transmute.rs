//! The philosopher's stone's world transmutation, from upstream's
//! `pe_world_transmutations/*.json` (baked into [`transmute_data`]).
//!
//! A rule names an origin block (an id, or an id plus the properties it matches
//! exactly) and the result the stone makes of it; sneaking takes the rule's
//! `alt`. The most specific origin wins, as upstream's `WorldTransmutation`
//! does.
use super::*;
use transmute_data::{Rule, RULES};

/// Properties a result keeps from the origin when the rule names none of its
/// own, so a sideways log stays sideways and a stair keeps its facing. A result
/// block without one of them is built without it.
const CARRY: [&str; 6] = ["axis", "facing", "half", "waterlogged", "type", "open"];

fn candidates(h: &dyn Host, state: BlockState) -> Option<Vec<&'static Rule>> {
    let from = state.block().id(h);
    let bs = h.block_states();
    let rules: Vec<&'static Rule> = RULES
        .iter()
        .filter(|r| r.origin == from)
        .filter(|r| {
            r.origin_props
                .iter()
                .all(|(k, v)| state.property(&bs, k).ok().flatten() == Some(*v))
        })
        .collect();
    (!rules.is_empty()).then_some(rules)
}

/// The state the stone turns `state` into, or None when no rule covers it.
pub fn state_for(h: &dyn Host, state: BlockState, sneaking: bool) -> Option<BlockState> {
    let rules = candidates(h, state)?;
    let rule = rules.iter().max_by_key(|r| r.origin_props.len())?;
    // Sneaking takes the rule's alternate result, as upstream's WorldTransmutation does.
    let (id, props) = match (sneaking, rule.alt) {
        (true, Some(alt)) => alt,
        _ => (rule.result, rule.result_props),
    };
    let block = h.block_key(id)?;
    let bs = h.block_states();
    let named = |k: &str| props.iter().any(|(p, _)| *p == k);
    let mut constraints: Vec<StateConstraint> =
        props.iter().map(|(k, v)| StateConstraint::new(*k, *v)).collect();
    for k in CARRY {
        if named(k) {
            continue;
        }
        if let Ok(Some(v)) = state.property(&bs, k) {
            constraints.push(StateConstraint::new(k, v.to_owned()));
        }
    }
    if let Ok(out) = BlockState::of(&bs, block, &constraints) {
        return Some(out);
    }
    // A carried property the result block lacks makes the whole state invalid;
    // fall back to the rule's own properties alone.
    let base: Vec<StateConstraint> =
        props.iter().map(|(k, v)| StateConstraint::new(*k, *v)).collect();
    BlockState::of(&bs, block, &base).ok()
}
