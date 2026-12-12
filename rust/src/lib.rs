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

//! Rust port of the OverPy compiler and decompiler (src/ of the TypeScript project).
//! See CONVENTIONS.md for how the TypeScript code maps to Rust.

#![allow(clippy::too_many_arguments)]
#![allow(clippy::collapsible_else_if)]
#![allow(clippy::collapsible_if)]
#![allow(clippy::needless_range_loop)]

pub mod allocator;
pub mod fxhash;
pub mod json;
pub mod js;
pub mod regex;
pub mod types;
pub mod god_classes;
pub mod global_vars;
pub mod quickjs;
pub mod prelude;
pub mod wasm_api;

pub mod data {
    pub mod documentation;
}

pub mod utils {
    pub mod ast;
    pub mod compilation;
    pub mod decompilation;
    pub mod file;
    pub mod logging;
    pub mod other;
    pub mod strings;
    pub mod tokens;
    pub mod translation;
    pub mod types;
    pub mod var_names;
}

pub mod compiler {
    pub mod compiler;
    pub mod tokenizer;
    pub mod parser;
    pub mod ast_parser;
    pub mod ast_to_workshop;
    pub mod translations;
    pub mod functions;
}

pub mod decompiler {
    pub mod decompiler;
    pub mod workshop_to_ast;
    pub mod ast_to_opy;
}

pub use compiler::compiler::{compile, CompileResult};
pub use utils::logging::OpyError;
