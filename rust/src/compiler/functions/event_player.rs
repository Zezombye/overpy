/*
 * This file is part of OverPy (https://github.com/Zezombye/overpy).
 * Copyright (c) 2019 Zezombye.
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, version 3.
 *
 * This program is distributed in the hope that it will be useful, but
 * WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU
 * General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <http://www.gnu.org/licenses/>.
 */

//! Port of src/compiler/functions/eventPlayer.ts.

use crate::prelude::*;
use crate::utils::other::get_rule_event_categories;

const PLAYER_CATEGORIES: &[&str] = &["player"];
const DAMAGE_CATEGORIES: &[&str] = &["damage"];
const HEALING_CATEGORIES: &[&str] = &["healing"];
const DAMAGE_OR_HEALING_CATEGORIES: &[&str] = &["damageOrHealing"];

//Generic function for all the event-related values
pub fn event_player(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let content_name = content.name();
    //JS: undefined for any other name
    let categories: Option<&'static [&'static str]> = match content_name.as_str() {
        "eventPlayer" => Some(PLAYER_CATEGORIES),

        "attacker" | "victim" | "eventDamage" | "eventWasEnvironment" => Some(DAMAGE_CATEGORIES),

        "healer" | "healee" | "eventHealing" | "eventWasHealthPack" => Some(HEALING_CATEGORIES),

        "eventWasCriticalHit" | "eventAbility" | "eventDirection" => Some(DAMAGE_OR_HEALING_CATEGORIES),

        _ => None,
    };
    //categories?.includes(category)
    let has_category = |category: &str| categories.map(|c| c.iter().any(|x| *x == category)).unwrap_or(false);

    let current_rule_event = compiler.current_rule_event.borrow().clone();
    let rule_event_categories: Vec<&'static str> = get_rule_event_categories(&current_rule_event);

    if current_rule_event == "__subroutine__" {
        let mut parent = content.parent();
        loop {
            let grandparent = match &parent {
                Some(p) => p.parent(),
                None => None,
            };
            match grandparent {
                Some(gp) => parent = Some(gp),
                None => break,
            }
        }

        if let Some(parent) = parent {
            if parent.is("__rule__") {
                let subroutine_name = parent.rule_attributes().subroutine_name.clone();
                if let Some(subroutine_name) = subroutine_name.filter(|x| !x.is_empty()) {
                    let mut subroutines = compiler.subroutines.borrow_mut();
                    //JS: the `!` non-null assertion, then a TypeError on the property assignment
                    let subroutine = subroutines.iter_mut().find(|x| x.name == subroutine_name).unwrap_or_else(|| panic!("TypeError: subroutine '{}' not found", subroutine_name));
                    if has_category("player") {
                        subroutine.has_event_player_vars = true;
                    }
                    if has_category("damage") {
                        subroutine.has_event_damage_vars = true;
                    }
                    if has_category("healing") {
                        subroutine.has_event_healing_vars = true;
                    }
                    if has_category("damageOrHealing") {
                        subroutine.has_event_damage_or_healing_vars = true;
                    }
                }
            }
        }
    } else {
        if let Some(categories) = categories {
            if !categories.iter().any(|c| rule_event_categories.iter().any(|r| r == c)) {
                if ["eventPlayer", "attacker", "victim", "healer", "healee"].contains(&content_name.as_str()) {
                    return Err(compiler.error(&format!("Cannot use '{}' with rule event '{}'", content_name, current_rule_event), None));
                } else {
                    compiler.warn("w_mismatched_event", &format!("Cannot use '{}' with rule event '{}'", content_name, current_rule_event), None);
                }
            }
        }
    }
    Ok(content.clone())
}
