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

//! Port of src/compiler/functions/sorted.ts.

use crate::prelude::*;

pub fn sorted(content: &Ast, _compiler: &OverPyCompiler) -> OpyResult<Ast> {
    //console.log(astToString(content));

    let sort_key = content.arg(1);
    if content.arg(0).is("__array__")
        && sort_key.is("__multiply__")
        && ((sort_key.arg(0).is("__number__") && sort_key.arg(0).arg(0).num_value() == -1.0 && sort_key.arg(1).is("__currentArrayIndex__"))
            || (sort_key.arg(0).is("__currentArrayIndex__") && sort_key.arg(1).is("__number__") && sort_key.arg(1).arg(0).num_value() == -1.0))
    {
        //sort by reverse index -> reverse the array
        let array = content.arg(0);
        let mut elements = array.args();
        elements.reverse();
        array.set_args(elements);
        return Ok(array);
    }

    content.set_name("__sortedArray__");
    let array_type = content.arg(0).type_();
    content.set_type(array_type);
    Ok(content.clone())
}
