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

//! Port of src/compiler/functions/rgb.ts.

use crate::prelude::*;
use crate::utils::ast::num_value;

/// `color[key] ?? default`, as a number (None if the member is set but is not a number, which never equals a number).
fn color_component(color: &Json, key: &str, default: f64) -> Option<f64> {
    match color.get(key) {
        None | Some(Json::Null) => Some(default),
        Some(Json::Number(n)) => Some(*n),
        Some(_) => None,
    }
}

pub fn rgb(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        if !compiler.optimize_strict.get() {
            //Convert colors to built-in values. This is a non-strict optimization as it differs in comparisons, truthiness, and string casting.
            //(r, g, b, a are named red, green, blue, alpha, as `g` would shadow the global data accessor)
            let values: Vec<Option<f64>> = content.args().iter().map(num_value).collect();
            if let (Some(red), Some(green), Some(blue), Some(alpha)) = (values[0], values[1], values[2], values[3]) {
                let color_literals = g().constant_values["ColorLiteral"].as_object().expect("constantValues.ColorLiteral is not an object");
                for (key, value) in color_literals.iter() {
                    if key == "description" || value.is_string() {
                        continue;
                    }
                    let color = value;
                    if color.get_truthy("onlyInOverpy") {
                        continue;
                    }
                    let (vr, vg, vb, va) = (color_component(color, "red", 0.0), color_component(color, "green", 0.0), color_component(color, "blue", 0.0), color_component(color, "alpha", 255.0));
                    if Some(red) == vr && Some(green) == vg && Some(blue) == vb && Some(alpha) == va {
                        let color_literal = compiler.ast_typed(key, "ColorLiteral")?;
                        return compiler.ast_args("__color__", vec![color_literal]);
                    }
                }
            }
        }
    }

    Ok(content.clone())
}
