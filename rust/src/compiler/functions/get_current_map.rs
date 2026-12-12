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

//! Port of src/compiler/functions/getCurrentMap.ts.

use crate::prelude::*;

pub fn get_current_map(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if let Some(parent) = content.parent() {
        if parent.is("__equals__") && (parent.arg(0).is("__map__") || parent.arg(1).is("__map__")) {
            return Ok(content.clone()); //__equals__ will handle the optimization
        }
    }

    //These maps cannot be detected using the workshop's raw getCurrentMap() as there are duplicates and the Map() function returns the wrong value
    let used_maps = compiler.used_maps.borrow().clone();
    let has_used_map = |map: &str| used_maps.iter().any(|x| x.as_str() == map);
    if has_used_map("colosseo") || has_used_map("esperanca") || has_used_map("samoa") || has_used_map("throne_of_anubis") {
        //This uses the least elements, even when there is only one map to detect
        let bugged_used_maps: Vec<&str> = ["colosseo", "esperanca", "samoa", "throne_of_anubis"].iter().copied().filter(|m| has_used_map(*m)).collect();
        let maps_str = bugged_used_maps.iter().map(|m| format!("Map.{}", m.to_uppercase())).collect::<Vec<_>>().join(", ");
        return compiler.parse_opy_macro(
            &format!("[{}, __getCurrentMap__()].filter(lambda x: \"{{}}\".format(__getCurrentMap__()) == x.split([]))[0]", maps_str),
            &[],
            &[],
            MacroCacheScope::NoCache,
        );
    }
    compiler.ast0("__getCurrentMap__")
}
