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

//! Port of src/compiler/functions/.setUltCharge.ts.

use crate::prelude::*;

pub fn member_set_ult_charge(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //Literal limit bypass if the literal is a float
    if content.arg(1).is("__number__") && !compiler.is_type_suitable(&Type::name("int"), &content.arg(1).type_(), true)? {
        let abs = compiler.ast_args("abs", vec![content.arg(1)])?;
        content.set_arg(1, abs);
    }

    Ok(content.clone())
}
