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

//! Port of src/compiler/functions/vect.ts.
//! `astParsingFunctions["Vector.LEFT"]` etc. are `vector_left` etc.

use crate::prelude::*;

pub fn vect(content: &Ast, _compiler: &OverPyCompiler) -> OpyResult<Ast> {
    Ok(content.clone())
}

//Unoptimize so that we can then do optimizations on eg Vector.LEFT*2
pub fn vector_left(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        return compiler.ast_args("vect", vec![compiler.get_ast_for_1(), compiler.get_ast_for_0(), compiler.get_ast_for_0()]);
    }
    Ok(content.clone())
}
pub fn vector_right(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        return compiler.ast_args("vect", vec![compiler.get_ast_for_minus_1(), compiler.get_ast_for_0(), compiler.get_ast_for_0()]);
    }
    Ok(content.clone())
}
pub fn vector_up(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        return compiler.ast_args("vect", vec![compiler.get_ast_for_0(), compiler.get_ast_for_1(), compiler.get_ast_for_0()]);
    }
    Ok(content.clone())
}
pub fn vector_down(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        return compiler.ast_args("vect", vec![compiler.get_ast_for_0(), compiler.get_ast_for_minus_1(), compiler.get_ast_for_0()]);
    }
    Ok(content.clone())
}
pub fn vector_forward(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        return compiler.ast_args("vect", vec![compiler.get_ast_for_0(), compiler.get_ast_for_0(), compiler.get_ast_for_1()]);
    }
    Ok(content.clone())
}
pub fn vector_backward(content: &Ast, compiler: &OverPyCompiler) -> OpyResult<Ast> {
    if compiler.enable_optimization.get() {
        return compiler.ast_args("vect", vec![compiler.get_ast_for_0(), compiler.get_ast_for_0(), compiler.get_ast_for_minus_1()]);
    }
    Ok(content.clone())
}
