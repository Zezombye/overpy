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

//! Port of src/compiler/functions/__hero__.ts.

use crate::prelude::*;

pub fn internal_hero(content: &Ast, _compiler: &OverPyCompiler) -> OpyResult<Ast> {
    let parent_name = content.parent().map(|p| p.name());
    let expects_hero_literal = content.expected_type().map(|t| t.is("HeroLiteral")).unwrap_or(false);
    if expects_hero_literal || parent_name.as_deref() == Some("__createWorkshopSetting__") || parent_name.as_deref() == Some("createWorkshopSettingHero") {
        Ok(content.arg(0))
    } else {
        Ok(content.clone())
    }
}
