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

//! Port of src/compiler/functions/.index.ts.

use crate::prelude::*;
use crate::utils::ast::{are_asts_always_equal, ast_is_literal};

pub fn member_index(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if content.arg(0).is("__array__") {
            if content.arg(0).nb_args() == 0 {
                return Ok(compiler.get_ast_for_minus_1());
            }
            let is_searched_value_literal = ast_is_literal(&content.arg(1), compiler)?;
            let mut are_all_array_values_literal = true;
            let mut i: usize = 0;
            while i < content.arg(0).nb_args() {
                let current_value = content.arg(0).arg(i);
                if !ast_is_literal(&current_value, compiler)? {
                    are_all_array_values_literal = false;
                }
                if are_asts_always_equal(&current_value, &content.arg(1)) {
                    if is_searched_value_literal && are_all_array_values_literal {
                        //We can return the index, as we know that no prior value matches (as all prior values are literals)
                        return Ok(compiler.get_ast_for_number(i as f64));
                    }
                    //We can break and slice the array up to this point, as the index cannot be greater than this
                    break;
                }
                i += 1;
            }
            //JS slice(0, i+1) clamps the end to the array length
            let array_args = content.arg(0).args();
            let end = (i + 1).min(array_args.len());
            content.arg(0).set_args(array_args[..end].to_vec());
            if is_searched_value_literal && are_all_array_values_literal {
                //No value matches
                return Ok(compiler.get_ast_for_minus_1());
            }
        }
    }

    Ok(content.clone())
}
