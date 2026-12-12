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

//! Port of src/utils/ast.ts.
//!
//! `Ast` is a cheap, shared handle (`Rc<RefCell<AstNode>>`) so that the JS semantics of object references are
//! kept: several places hold the same node, mutate it in place, and compare nodes by identity.
//! - `ast.clone()` (the Rust `Clone` trait) copies the HANDLE. The JS `ast.clone()` (deep copy) is `ast.deep_clone()`.
//! - Accessors (`name()`, `arg(i)`, `args()`, ...) borrow the node briefly and return owned values, so they can
//!   be chained freely: `content.arg(0).arg(0).num_value()`.
//! - `parent` is a strong reference, like in JS: a node keeps its parent alive even after the parent was removed from
//!   the tree (eg rule conditions keep their `@Condition` annotation node as parent, which `parseAst` relies on).
//!   This creates parent<->child reference cycles: every node is registered in a thread-local registry (weak refs),
//!   and `break_ast_reference_cycles()` clears all parent pointers once a compilation/decompilation is over, so that
//!   the ASTs get freed.

use std::cell::{Ref, RefCell, RefMut};
use crate::fxhash::FxHashSet as HashSet;
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

use crate::global_vars::g;
use crate::god_classes::OverPyCompiler;
use crate::types::{ArgDef, ArgDefault, AstMacroArg, FileStack, MacroCacheScope, RcStr, StringToken, StringTokenType, Type};
use crate::utils::logging::{function_name_to_string, OpyResult};

/// Port of the object returned by the `ruleAttributes` getter / assigned to it.
/// Every field is optional because the TS code distinguishes missing keys (`"name" in ruleAttributes`,
/// `ruleAttributes.event === undefined`) from present ones.
#[derive(Clone, Debug, Default)]
pub struct RuleAttributes {
    pub is_delimiter: Option<bool>,
    pub is_disabled: Option<bool>,
    pub name: Option<String>,
    pub event: Option<String>,
    pub event_team: Option<String>,
    pub event_player: Option<String>,
    pub subroutine_name: Option<String>,
    pub conditions: Option<Vec<Ast>>,
    pub condition_comments: Option<Vec<Option<String>>>,
}

impl RuleAttributes {
    /// The object created by the `ruleAttributes` getter on first access.
    pub fn getter_default() -> RuleAttributes {
        RuleAttributes {
            is_delimiter: Some(false),
            is_disabled: Some(false),
            name: Some(String::new()),
            event: Some(String::new()),
            ..Default::default()
        }
    }
    /// `!!ruleAttributes.isDelimiter`
    pub fn is_delimiter(&self) -> bool {
        self.is_delimiter.unwrap_or(false)
    }
    /// `!!ruleAttributes.isDisabled`
    pub fn is_disabled(&self) -> bool {
        self.is_disabled.unwrap_or(false)
    }
    /// Copy as done by `cloneRuleAttributes`: arrays are shallow-copied (the condition ASTs are shared).
    fn clone_for_ast_clone(&self) -> RuleAttributes {
        self.clone()
    }
}

pub struct AstNode {
    pub name: RcStr,
    pub args: Vec<Ast>,
    pub children: Vec<Ast>,
    pub type_: Type,
    /// Only used for number literals; NaN when not set (JS: undefined).
    pub num_value: f64,
    pub file_stack: FileStack,
    /// Used for the debug() function
    pub token_args_str: Option<String>,
    /// Used for __customString__
    pub string_tokens: Option<Vec<StringToken>>,
    /// Used for translated strings, if set to true then player var won't be used
    pub is_spectator_translation: bool,
    /// Used for translated strings, if true then the resulting string array won't be indexed and will need to be indexed later on with the _() function
    pub force_not_resolving_translation: bool,
    /// Used for gotos, if true then the goto doesn't jump to another scope and can be optimized more easily. For now, only set on automatically generated gotos
    pub is_goto_in_same_scope: bool,
    /// true if it is the "if true" from a switch
    pub is_switch_if: bool,
    pub arg_index: i64,
    pub child_index: i64,
    pub was_parsed: bool,
    /// Only rules have attributes, so the object is created on first access (see `Ast::rule_attributes`).
    /// Boxed: only rules have attributes, and inline they would make every node ~170 bytes bigger.
    pub rule_attributes: Option<Box<RuleAttributes>>,
    pub do_not_reparse: bool,
    pub original_name: Option<String>,
    pub parent: Option<Ast>,
    pub expected_type: Option<Type>,
    pub comment: Option<String>,
    pub is_disabled: bool,
    /// None = empty. Shared with the per-function cache of set_client_side_reevaluated_arg_indexes.
    pub client_side_reevaluated_arg_indexes: Option<Rc<[usize]>>,
}

#[derive(Clone)]
pub struct Ast(pub Rc<RefCell<AstNode>>);

impl fmt::Debug for Ast {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        //Does not follow the parent pointer (it would recurse forever).
        let n = self.b();
        let mut d = f.debug_struct("Ast");
        d.field("name", &n.name).field("type", &n.type_);
        if !n.args.is_empty() {
            d.field("args", &n.args);
        }
        if !n.children.is_empty() {
            d.field("children", &n.children);
        }
        d.finish()
    }
}

impl Ast {
    /// Builds a node without any of the constructor logic (type inference, numValue, parent pointers).
    /// Prefer `compiler.ast(...)`, the equivalent of `new Ast(...)`.
    pub fn raw(name: RcStr, args: Vec<Ast>, children: Vec<Ast>, type_: Type, file_stack: FileStack) -> Ast {
        Ast::from_node(AstNode {
            name,
            args,
            children,
            type_,
            num_value: f64::NAN,
            file_stack,
            token_args_str: None,
            string_tokens: None,
            is_spectator_translation: false,
            force_not_resolving_translation: false,
            is_goto_in_same_scope: false,
            is_switch_if: false,
            arg_index: 0,
            child_index: 0,
            was_parsed: false,
            rule_attributes: None,
            do_not_reparse: false,
            original_name: None,
            parent: None,
            expected_type: None,
            comment: None,
            is_disabled: false,
            client_side_reevaluated_arg_indexes: None,
        })
    }

    /// Wraps a node, registering it for `break_ast_reference_cycles`.
    fn from_node(node: AstNode) -> Ast {
        let ast = Ast(Rc::new(RefCell::new(node)));
        AST_REGISTRY.with(|r| r.borrow_mut().push(Rc::downgrade(&ast.0)));
        ast
    }

    /// Immutable borrow of the node. Do not hold it across calls that may mutate the same node.
    pub fn b(&self) -> Ref<'_, AstNode> {
        self.0.borrow()
    }
    /// Mutable borrow of the node. Do not hold it across calls that may access the same node.
    pub fn m(&self) -> RefMut<'_, AstNode> {
        self.0.borrow_mut()
    }
    /// Identity comparison (JS `a === b` on objects).
    pub fn ptr_eq(&self, other: &Ast) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub fn name(&self) -> RcStr {
        self.b().name.clone()
    }
    /// `ast.name === name`
    pub fn is(&self, name: &str) -> bool {
        self.b().name == name
    }
    /// `[...].includes(ast.name)`
    pub fn name_in(&self, names: &[&str]) -> bool {
        let n = self.b();
        names.iter().any(|x| *x == n.name)
    }
    pub fn name_starts_with(&self, prefix: &str) -> bool {
        self.b().name.starts_with(prefix)
    }
    pub fn set_name(&self, name: impl Into<RcStr>) {
        self.m().name = name.into();
    }

    pub fn args(&self) -> Vec<Ast> {
        self.b().args.clone()
    }
    /// `ast.args[i]`. Panics if out of range (JS would yield undefined and throw a TypeError on use).
    pub fn arg(&self, i: usize) -> Ast {
        let n = self.b();
        match n.args.get(i) {
            Some(a) => a.clone(),
            None => panic!("Ast '{}': arg index {} out of range ({} args)", n.name, i, n.args.len()),
        }
    }
    pub fn nb_args(&self) -> usize {
        self.b().args.len()
    }
    pub fn set_arg(&self, i: usize, arg: Ast) {
        self.m().args[i] = arg;
    }
    pub fn set_args(&self, args: Vec<Ast>) {
        self.m().args = args;
    }
    pub fn push_arg(&self, arg: Ast) {
        self.m().args.push(arg);
    }

    pub fn children(&self) -> Vec<Ast> {
        self.b().children.clone()
    }
    pub fn child(&self, i: usize) -> Ast {
        let n = self.b();
        match n.children.get(i) {
            Some(c) => c.clone(),
            None => panic!("Ast '{}': child index {} out of range ({} children)", n.name, i, n.children.len()),
        }
    }
    pub fn nb_children(&self) -> usize {
        self.b().children.len()
    }
    pub fn set_child(&self, i: usize, child: Ast) {
        self.m().children[i] = child;
    }
    pub fn set_children(&self, children: Vec<Ast>) {
        self.m().children = children;
    }
    pub fn push_child(&self, child: Ast) {
        self.m().children.push(child);
    }

    pub fn type_(&self) -> Type {
        self.b().type_.clone()
    }
    /// `ast.type === s`
    pub fn type_is(&self, s: &str) -> bool {
        self.b().type_.is(s)
    }
    pub fn set_type(&self, type_: impl Into<Type>) {
        self.m().type_ = type_.into();
    }
    pub fn num_value(&self) -> f64 {
        self.b().num_value
    }
    pub fn set_num_value(&self, v: f64) {
        self.m().num_value = v;
    }
    pub fn file_stack(&self) -> FileStack {
        self.b().file_stack.clone()
    }
    pub fn set_file_stack(&self, file_stack: FileStack) {
        self.m().file_stack = file_stack;
    }
    pub fn comment(&self) -> Option<String> {
        self.b().comment.clone()
    }
    pub fn set_comment(&self, comment: Option<String>) {
        self.m().comment = comment;
    }
    pub fn original_name(&self) -> Option<String> {
        self.b().original_name.clone()
    }
    pub fn set_original_name(&self, name: Option<String>) {
        self.m().original_name = name;
    }
    pub fn string_tokens(&self) -> Option<Vec<StringToken>> {
        self.b().string_tokens.clone()
    }
    pub fn set_string_tokens(&self, tokens: Option<Vec<StringToken>>) {
        self.m().string_tokens = tokens;
    }
    pub fn arg_index(&self) -> i64 {
        self.b().arg_index
    }
    pub fn set_arg_index(&self, i: i64) {
        self.m().arg_index = i;
    }
    pub fn child_index(&self) -> i64 {
        self.b().child_index
    }
    pub fn set_child_index(&self, i: i64) {
        self.m().child_index = i;
    }
    pub fn was_parsed(&self) -> bool {
        self.b().was_parsed
    }
    pub fn set_was_parsed(&self, v: bool) {
        self.m().was_parsed = v;
    }
    pub fn do_not_reparse(&self) -> bool {
        self.b().do_not_reparse
    }
    pub fn set_do_not_reparse(&self, v: bool) {
        self.m().do_not_reparse = v;
    }
    pub fn expected_type(&self) -> Option<Type> {
        self.b().expected_type.clone()
    }
    pub fn set_expected_type(&self, t: Option<Type>) {
        self.m().expected_type = t;
    }

    /// `ast.parent`
    pub fn parent(&self) -> Option<Ast> {
        self.b().parent.clone()
    }
    /// `ast.parent = parent`
    pub fn set_parent(&self, parent: Option<&Ast>) {
        self.m().parent = parent.cloned();
    }

    /// `ast.ruleAttributes` (getter): creates the default attributes object on first access.
    /// Returns a guard on the node; drop it before calling anything that may access this node.
    pub fn rule_attributes(&self) -> RefMut<'_, RuleAttributes> {
        RefMut::map(self.m(), |n| &mut **n.rule_attributes.get_or_insert_with(|| Box::new(RuleAttributes::getter_default())))
    }
    /// `ast.ruleAttributes = value`
    pub fn set_rule_attributes(&self, attributes: RuleAttributes) {
        self.m().rule_attributes = Some(Box::new(attributes));
    }

    /// The JS `ast.clone()`: deep copy of the node and of its args/children (the parent pointer is shared).
    pub fn deep_clone(&self) -> Ast {
        let n = self.b();
        //Built like `new Ast(this.compiler, this.name, clonedArgs, clonedChildren, this.type)`: the args/children get their parent set to the clone.
        let cloned_args: Vec<Ast> = n.args.iter().map(|a| a.deep_clone()).collect();
        let cloned_children: Vec<Ast> = n.children.iter().map(|c| c.deep_clone()).collect();
        let clone = Ast::from_node(AstNode {
            name: n.name.clone(),
            args: cloned_args,
            children: cloned_children,
            type_: n.type_.clone(),
            num_value: n.num_value,
            file_stack: n.file_stack.clone(),
            token_args_str: n.token_args_str.clone(),
            string_tokens: n.string_tokens.clone(),
            is_spectator_translation: n.is_spectator_translation,
            //Not copied by the TS clone()
            force_not_resolving_translation: false,
            is_goto_in_same_scope: n.is_goto_in_same_scope,
            is_switch_if: n.is_switch_if,
            arg_index: n.arg_index,
            child_index: n.child_index,
            was_parsed: n.was_parsed,
            rule_attributes: n.rule_attributes.as_ref().map(|r| Box::new(r.clone_for_ast_clone())),
            do_not_reparse: n.do_not_reparse,
            original_name: n.original_name.clone(),
            parent: n.parent.clone(),
            expected_type: n.expected_type.clone(),
            comment: n.comment.clone(),
            is_disabled: n.is_disabled,
            //Not copied by the TS clone()
            client_side_reevaluated_arg_indexes: None,
        });
        drop(n);
        {
            let c = clone.b();
            for a in c.args.iter().chain(c.children.iter()) {
                a.set_parent(Some(&clone));
            }
        }
        clone
    }
}

thread_local! {
    /// Every node created on this thread since the last `break_ast_reference_cycles()` (see the module docs).
    static AST_REGISTRY: RefCell<Vec<Weak<RefCell<AstNode>>>> = const { RefCell::new(Vec::new()) };
}

/// Clears the parent pointer of every live node created since the last call, which breaks the parent<->child
/// reference cycles so that the ASTs can be freed. Call it once a compilation/decompilation is over (the
/// ASTs stay usable, but `parent()` returns None afterwards). ASTs kept in long-lived caches are unaffected
/// except for their parent pointers.
pub fn break_ast_reference_cycles() {
    let nodes = AST_REGISTRY.with(|r| std::mem::take(&mut *r.borrow_mut()));
    for node in nodes.iter().filter_map(|w| w.upgrade()) {
        //Take the parent out before dropping it, so that dropping a parent never happens while this node is borrowed.
        let parent = node.borrow_mut().parent.take();
        drop(parent);
    }
}

/// `arg.default` of getAstForArgDefault: either data (built-in functions) or an already parsed AST (user macros).
#[derive(Clone, Copy)]
enum DefaultValue<'a> {
    Data(&'a ArgDefault),
    Ast(&'a Ast),
}

impl OverPyCompiler {
    /// `new Ast(this, name, args, children, type)` / `this.Ast(name, args, children, type)`.
    pub fn ast(&self, name: &str, args: Vec<Ast>, children: Vec<Ast>, type_: Option<Type>) -> OpyResult<Ast> {
        let type_ = match type_ {
            Some(t) => t,
            None => {
                if let Some(func) = g().func_kw.get(name) {
                    func.return_.clone()
                } else if !self.is_decompiler && self.ast_macros.borrow().contains_key(name) {
                    let macros = self.ast_macros.borrow();
                    let lines = &macros.get(name).unwrap().lines;
                    if lines.len() > 2 {
                        Type::name("void")
                    } else {
                        lines[0].type_()
                    }
                } else if name.starts_with('$') {
                    //macro arg
                    Type::name("Value")
                } else {
                    return Err(self.error(&format!("Unknown function name '{}'", name), None));
                }
            }
        };
        //Equivalent to isTypeSuitable("FloatLiteral", this.type, false), but faster for the common case of a string type (this constructor is called for every AST node)
        let is_number = match &type_ {
            Type::Name(n) => g().type_matrix_sets.get("FloatLiteral").map(|s| s.contains(&**n)).unwrap_or(false),
            _ => self.is_type_suitable(&Type::name("FloatLiteral"), &type_, false)?,
        };
        let ast = Ast::raw(RcStr::from(name), args, children, type_, self.file_stack());
        if is_number {
            ast.set_num_value(crate::js::str_to_num(name));
        }
        {
            let n = ast.b();
            for arg in n.args.iter().chain(n.children.iter()) {
                arg.set_parent(Some(&ast));
            }
        }
        Ok(ast)
    }
    /// `this.Ast(name)`
    pub fn ast0(&self, name: &str) -> OpyResult<Ast> {
        self.ast(name, Vec::new(), Vec::new(), None)
    }
    /// `this.Ast(name, args)`
    pub fn ast_args(&self, name: &str, args: Vec<Ast>) -> OpyResult<Ast> {
        self.ast(name, args, Vec::new(), None)
    }
    /// `this.Ast(name, [], [], type)`
    pub fn ast_typed(&self, name: &str, type_: impl Into<Type>) -> OpyResult<Ast> {
        self.ast(name, Vec::new(), Vec::new(), Some(type_.into()))
    }
    /// Builds an AST of a built-in function/literal that is known to exist (used by the getAstForX helpers).
    /// Failing here is an internal bug, not a user error.
    fn known_ast(&self, name: &str, args: Vec<Ast>, type_: Option<Type>) -> Ast {
        match self.ast(name, args, Vec::new(), type_) {
            Ok(ast) => ast,
            Err(e) => panic!("Internal error: could not build the built-in AST '{}': {}", name, e.message),
        }
    }

    /// Used for when the body of a control flow statement will never execute, such as "if false".
    /// The TS version takes `parent.children` and mutates that array in place; the Rust version takes the parent node.
    pub fn make_children_useless(&self, parent: &Ast) {
        //If the current rule has a variable goto, then we cannot make the instructions useless, as we don't know whether they will execute.
        if parent.nb_children() == 0 || self.current_rule_has_variable_goto.get() {
            return;
        }

        //Recursively check through the tree to see if there are labels that we must decrement the amount of references to.
        fn check_for_distance_to(compiler: &OverPyCompiler, content: &Ast) {
            for arg in content.args() {
                if arg.is("__distanceTo__") {
                    let label = arg.arg(0).name();
                    *compiler.current_rule_label_access.borrow_mut().entry(label.to_string()).or_insert(0) -= 1;
                } else {
                    check_for_distance_to(compiler, &arg);
                }
            }
        }

        let mut found_label = false;
        let nb = parent.nb_children();
        for i in 0..nb {
            //Check if there is a label that is accessed at least once. If yes, then the actions below could still be executed; therefore, don't make them useless.
            if found_label {
                break;
            }
            let child = parent.child(i);
            check_for_distance_to(self, &child);
            self.make_children_useless(&child);
            if child.type_is("Label") {
                let access = self.current_rule_label_access.borrow().get(&*child.name()).copied();
                //JS: undefined > 0 is false
                if access.map(|a| a > 0).unwrap_or(false) {
                    found_label = true;
                }
            } else {
                let useless = self.get_ast_for_useless_instruction();
                parent.set_child(i, useless);
            }
        }
    }

    //Should check for any function which can return a different value if called twice within the same action.
    //For now, only random functions fit that criteria
    pub fn ast_contains_random(&self, ast: &Ast) -> OpyResult<bool> {
        self.ast_contains_functions(ast, &["random.randint", "random.uniform", "random.choice", "random.shuffle"], false, None)
    }

    /// `astContainsFunctions(ast, functionNames, errorOnTrue = false, type = undefined)`
    pub fn ast_contains_functions(&self, ast: &Ast, function_names: &[&str], error_on_true: bool, type_: Option<&Type>) -> OpyResult<bool> {
        if ast.name_in(function_names) && (type_.is_none() || self.is_type_suitable(type_.unwrap(), &ast.type_(), true)?) {
            if error_on_true {
                return Err(self.error(&format!("Cannot have the {} in this context", function_name_to_string(ast)), Some(&ast.file_stack())));
            }
            return Ok(true);
        }
        for arg in ast.args() {
            if self.ast_contains_functions(&arg, function_names, error_on_true, type_)? {
                if error_on_true {
                    return Err(self.error(&format!("Cannot have the {} in this context", function_name_to_string(ast)), Some(&arg.file_stack())));
                }
                return Ok(true);
            }
        }
        for child in ast.children() {
            if self.ast_contains_functions(&child, function_names, error_on_true, type_)? {
                if error_on_true {
                    return Err(self.error(&format!("Cannot have the {} in this context", function_name_to_string(ast)), Some(&child.file_stack())));
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn warn_on_dark_color(&self, color_ast: &Ast) -> OpyResult<()> {
        for color in ["RED", "VIOLET", "PURPLE"] {
            if self.ast_contains_functions(color_ast, &[color], false, Some(&Type::name("ColorLiteral")))? {
                self.warn("w_dark_color", &format!("The color '{}' is hard to see. Consider using LIGHT_{} instead.", color, color), Some(&color_ast.file_stack()));
            }
        }
        Ok(())
    }

    //Most functions, during optimization, will need to replace themselves or their arguments by a few common values.
    fn get_ast_for_number_literal(&self, literal: &str, literal_type: &str, type_: &str) -> Ast {
        let lit = self.known_ast(literal, Vec::new(), Some(Type::name(literal_type)));
        self.known_ast("__number__", vec![lit], Some(Type::name(type_)))
    }
    pub fn get_ast_for_0(&self) -> Ast {
        self.get_ast_for_number_literal("0", "UnsignedIntLiteral", "int")
    }
    pub fn get_ast_for_1(&self) -> Ast {
        self.get_ast_for_number_literal("1", "UnsignedIntLiteral", "int")
    }
    pub fn get_ast_for_minus_1(&self) -> Ast {
        self.get_ast_for_number_literal("-1", "SignedIntLiteral", "signed int")
    }
    pub fn get_ast_for_2(&self) -> Ast {
        self.get_ast_for_number_literal("2", "UnsignedIntLiteral", "int")
    }
    pub fn get_ast_for_0_016(&self) -> Ast {
        self.get_ast_for_number_literal("0.016", "UnsignedFloatLiteral", "unsigned float")
    }
    pub fn get_ast_for_0_001(&self) -> Ast {
        self.get_ast_for_number_literal("0.001", "UnsignedFloatLiteral", "unsigned float")
    }
    pub fn get_ast_for_0_0001(&self) -> Ast {
        self.get_ast_for_number_literal("0.0001", "UnsignedFloatLiteral", "unsigned float")
    }
    pub fn get_ast_for_255(&self) -> Ast {
        self.get_ast_for_number_literal("255", "UnsignedIntLiteral", "int")
    }
    pub fn get_ast_for_10000(&self) -> Ast {
        self.get_ast_for_number_literal("10000", "UnsignedIntLiteral", "int")
    }
    pub fn get_ast_for_10_million(&self) -> Ast {
        self.get_ast_for_number_literal("10000000", "UnsignedIntLiteral", "int")
    }
    pub fn get_ast_for_infinity(&self) -> Ast {
        self.get_ast_for_number_literal("999999999999", "UnsignedIntLiteral", "unsigned int")
    }
    pub fn get_ast_for_minus_infinity(&self) -> Ast {
        self.get_ast_for_number_literal("-999999999999", "SignedIntLiteral", "signed int")
    }
    pub fn get_ast_for_e(&self) -> Ast {
        self.get_ast_for_number_literal("2.718281828459045", "UnsignedFloatLiteral", "unsigned float")
    }
    pub fn get_ast_for_number(&self, nb: f64) -> Ast {
        let is_integer = crate::js::is_integer(nb);
        let type_ = format!("{} {}", if nb >= 0.0 { "unsigned" } else { "signed" }, if is_integer { "int" } else { "float" });
        let literal_type = format!("{}{}", if nb >= 0.0 { "Unsigned" } else { "Signed" }, if is_integer { "IntLiteral" } else { "FloatLiteral" });
        self.get_ast_for_number_literal(&crate::js::num_to_str(nb), &literal_type, &type_)
    }
    pub fn get_ast_for_bool(&self, b: bool) -> Ast {
        if b {
            self.get_ast_for_true()
        } else {
            self.get_ast_for_false()
        }
    }
    pub fn get_ast_for_null(&self) -> Ast {
        self.known_ast("null", Vec::new(), None)
    }
    pub fn get_ast_for_false(&self) -> Ast {
        self.known_ast("false", Vec::new(), None)
    }
    pub fn get_ast_for_true(&self) -> Ast {
        self.known_ast("true", Vec::new(), None)
    }
    pub fn get_ast_for_color_white(&self) -> Ast {
        let lit = self.known_ast("WHITE", Vec::new(), Some(Type::name("ColorLiteral")));
        self.known_ast("__color__", vec![lit], None)
    }
    pub fn get_ast_for_team_all(&self) -> Ast {
        let lit = self.known_ast("ALL", Vec::new(), Some(Type::name("TeamLiteral")));
        self.known_ast("__team__", vec![lit], None)
    }
    pub fn get_ast_for_useless_instruction(&self) -> Ast {
        self.known_ast("pass", Vec::new(), None)
    }
    pub fn get_ast_for_end(&self) -> Ast {
        self.known_ast("__end__", Vec::new(), None)
    }
    pub fn get_ast_for_empty_array(&self) -> Ast {
        self.known_ast("__array__", Vec::new(), None)
    }
    pub fn get_ast_for_null_vector(&self) -> Ast {
        let args = vec![self.get_ast_for_0(), self.get_ast_for_0(), self.get_ast_for_0()];
        self.known_ast("vect", args, None)
    }
    pub fn get_ast_for_vector(&self, x: f64, y: f64, z: f64) -> Ast {
        let args = vec![self.get_ast_for_number(x), self.get_ast_for_number(y), self.get_ast_for_number(z)];
        self.known_ast("vect", args, None)
    }
    pub fn get_ast_for_current_array_index(&self) -> Ast {
        self.known_ast("__currentArrayIndex__", Vec::new(), None)
    }
    /// `getAstForCustomString(content, formatArgs = [])`
    pub fn get_ast_for_custom_string(&self, content: &str, format_args: Vec<Ast>) -> OpyResult<Ast> {
        let mut args = vec![self.ast_typed(content, "CustomStringLiteral")?];
        args.extend(format_args);
        let result = self.ast_args("__customString__", args)?;
        result.set_string_tokens(Some(self.parse_string_tokens(content, false)));
        crate::compiler::functions::internal_custom_string::internal_custom_string(&result, self)
    }
    pub fn get_ast_for_fuckton_of_spaces(&self) -> OpyResult<Ast> {
        self.get_ast_for_custom_string(&"\u{2003}".repeat(170), Vec::new())
    }

    /// `getAstForArgDefault(arg)` for built-in function arguments.
    pub fn get_ast_for_arg_default(&self, arg: &ArgDef) -> OpyResult<Ast> {
        self.get_ast_for_default_value(arg.default.as_ref().map(DefaultValue::Data), &arg.type_)
    }
    /// `getAstForArgDefault(arg)` for the arguments of user-declared macros (whose default is an already parsed AST).
    pub fn get_ast_for_macro_arg_default(&self, arg: &AstMacroArg) -> OpyResult<Ast> {
        self.get_ast_for_default_value(arg.default.as_ref().map(DefaultValue::Ast), &arg.type_)
    }
    /// Body of `getAstForArgDefault`, taking `arg.default` and `arg.type`.
    fn get_ast_for_default_value(&self, default: Option<DefaultValue>, arg_type: &Type) -> OpyResult<Ast> {
        match default {
            Some(DefaultValue::Data(ArgDefault::Bool(true))) => return Ok(self.get_ast_for_true()),
            Some(DefaultValue::Data(ArgDefault::Bool(false))) => return Ok(self.get_ast_for_false()),
            Some(DefaultValue::Data(ArgDefault::Null)) => return Ok(self.get_ast_for_null()),
            Some(DefaultValue::Data(ArgDefault::Number(n))) => return Ok(self.get_ast_for_number(*n)),
            _ => {}
        }
        let default_str: Option<&str> = match default {
            Some(DefaultValue::Data(ArgDefault::Str(s))) => Some(s.as_str()),
            _ => None,
        };
        match default_str {
            Some("getAllPlayers()") => {
                let team = self.get_ast_for_team_all();
                return self.ast_args("getPlayers", vec![team]);
            }
            Some("vect(0,0,0)") => return Ok(self.get_ast_for_null_vector()),
            Some("Math.INFINITY") => return Ok(self.get_ast_for_infinity()),
            Some("Math.E") => return Ok(self.get_ast_for_e()),
            _ => {}
        }
        if let Some(type_name) = arg_type.as_name() {
            if g().constant_values.has(type_name) {
                //JS: this.Ast(arg.default, [], [], arg.type)
                let name = match default {
                    Some(DefaultValue::Data(ArgDefault::Str(s))) => s.clone(),
                    Some(DefaultValue::Ast(a)) => a.name().to_string(),
                    _ => return Err(self.error(&format!("Missing default value for argument of type '{}'", type_name), None)),
                };
                return self.ast(&name, Vec::new(), Vec::new(), Some(arg_type.clone()));
            }
            if let Some((enum_func, enum_type)) = crate::compiler::parser::built_in_enum_name_to_ast_info(type_name) {
                let name = match default {
                    Some(DefaultValue::Data(ArgDefault::Str(s))) => s.clone(),
                    Some(DefaultValue::Ast(a)) => a.name().to_string(),
                    _ => return Err(self.error(&format!("Missing default value for argument of type '{}'", type_name), None)),
                };
                let lit = self.ast_typed(&name, enum_type)?;
                return self.ast_args(enum_func, vec![lit]);
            }
        }
        match default {
            Some(DefaultValue::Ast(a)) => Ok(a.deep_clone()),
            Some(DefaultValue::Data(ArgDefault::Str(s))) => {
                //Argument defaults are internal data, so the parsed AST is cached by parseOpyMacro.
                //A fresh compiler is used as "this" may be the decompiler, which has no parseOpyMacro.
                OverPyCompiler::new().parse_opy_macro(s, &[], &[], MacroCacheScope::Global)
            }
            _ => Err(self.error("Argument has no default value", None)),
        }
    }
}

//https://workshop.elohell.gg/wiki/bRQhecrRn/Data+type+comparisons/
/// Returns true if, when compared to "false", it returns true.
pub fn is_definitely_falsy(content: &Ast) -> bool {
    if content.name_in(&["__emptyArray__", "false", "null"]) {
        return true;
    }
    if content.is("__array__") && content.nb_args() == 0 {
        return true;
    }
    //Test for null vector: vect(0,0,0)
    //This makes some optimizations bug out
    //Test for number 0
    if content.is("__number__") {
        return content.arg(0).num_value() == 0.0;
    }
    //Test for arrays, cast as 1st element
    if content.is("__array__") {
        return is_definitely_falsy(&content.arg(0));
    }
    //Test for empty string
    if (content.is("__customString__") || content.is("__localizedString__")) && content.arg(0).is("") {
        return true;
    }
    //The rgb function is falsy with any values, but given it is probably a bug, I am not putting it here in case it randomly breaks in the future.
    false
}

/// Returns true if, when compared to "false", it returns false.
/// Not the exact opposite of isDefinitelyFalsy, as in most cases, we can't know either.
pub fn is_definitely_truthy(content: &Ast) -> bool {
    if content.is("true") {
        return true;
    }
    //Test for non-null vector
    if content.is("vect") {
        return is_definitely_truthy(&content.arg(0)) || is_definitely_truthy(&content.arg(1)) || is_definitely_truthy(&content.arg(2));
    }
    //Test for number other than 0
    if content.is("__number__") {
        return content.arg(0).num_value() != 0.0;
    }
    //Test for arrays, cast as 1st element
    if content.is("__array__") {
        return is_definitely_truthy(&content.arg(0));
    }
    //Test for built-in enums
    if content.name_in(&["__hero__", "__map__", "__gamemode__", "__team__", "__button__", "__color__"]) {
        return true;
    }
    //Test for non-empty string. Note: the string could technically not be empty, but only have formatters that could be empty
    if content.is("__customString__") || content.is("__localizedString__") {
        let tokens = content.string_tokens().expect("string AST without stringTokens");
        return tokens.iter().filter(|x| x.type_ != StringTokenType::Arg).count() > 0;
    }
    false
}

const RANDOM_FUNCTIONS: [&str; 4] = ["random.randint", "random.uniform", "random.choice", "random.shuffle"];

/// Determines whether the two provided ASTs always evaluate to the same value.
/// This function will check for random value functions, and will return false if any are found.
pub fn are_asts_always_equal(a: &Ast, b: &Ast) -> bool {
    if a.name() != b.name() {
        return false;
    }
    if a.name_in(&RANDOM_FUNCTIONS) {
        return false;
    }
    let (a_args, b_args) = (a.args(), b.args());
    if a_args.len() != b_args.len() {
        return false;
    }
    a_args.iter().zip(b_args.iter()).all(|(x, y)| are_asts_always_equal(x, y))
}

/// Returns true if in the 2nd argument of filtered/mapped array, in which case a filtered/mapped array cannot be used
pub fn ast_is_in_lambda_function(ast: &Ast) -> bool {
    let parent = match ast.parent() {
        Some(p) => p,
        None => return false,
    };
    if parent.name_in(&["__filteredArray__", "__mappedArray__"]) && parent.arg_index() == 1 {
        return true;
    }
    ast_is_in_lambda_function(&parent)
}

/// Types that are "literally literals": the AST is a leaf and does not need to be parsed/optimized.
/// Computed on first use, as constantValues is completed by post-load tasks (HeroLiteral, MapLiteral, etc).
pub fn get_literal_types() -> &'static HashSet<String> {
    static LITERAL_TYPES: OnceLock<HashSet<String>> = OnceLock::new();
    LITERAL_TYPES.get_or_init(|| {
        let mut set: HashSet<String> = ["IntLiteral", "UnsignedIntLiteral", "SignedIntLiteral", "FloatLiteral", "UnsignedFloatLiteral", "SignedFloatLiteral", "GlobalVariable", "PlayerVariable", "Subroutine", "HeroLiteral", "MapLiteral", "GamemodeLiteral", "TeamLiteral", "ButtonLiteral", "StringLiteral", "LocalizedStringLiteral", "CustomStringLiteral"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        set.extend(g().constant_values.keys());
        for built_in_enum in ["Hero", "Map", "Gamemode", "Team", "Button", "Color"] {
            set.remove(built_in_enum);
        }
        set
    })
}

/// See global_vars.rs for the definition of "literal".
/// The TS version uses `ast.compiler`; the Rust version takes the compiler explicitly.
pub fn ast_is_literal(ast: &Ast, compiler: &OverPyCompiler) -> OpyResult<bool> {
    let type_ = ast.type_();
    //Check for literally literals
    if let Type::Name(n) = &type_ {
        if get_literal_types().contains(&**n) {
            return Ok(true);
        }
    }

    //Skip internal types, those are not literals
    if type_.is("Type") || type_.is("Label") || type_.is("DictKey") {
        return Ok(false);
    }

    let name = ast.name();
    let func = match g().func_kw.get(&*name) {
        Some(f) => f,
        None => return Err(compiler.error(&format!("Unknown function name '{}'", name), Some(&ast.file_stack()))),
    };
    if !func.is_literal {
        //Custom strings with no formatters are considered literals
        //...unless they're not. Eg in Turkish, the "am" string is censored. Owware compares "am" to "**" to check if the censor is active.
        //This is so niche that I'm putting it behind optimizeStrict.
        if name == "__customString__" && ast.nb_args() == 1 && !compiler.optimize_strict.get() {
            return Ok(true);
        }
        return Ok(false);
    }
    for arg in ast.args().iter() {
        if !ast_is_literal(arg, compiler)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Shorthand to get the number value of a number literal, used in many optimizations
pub fn num_value(ast: &Ast) -> Option<f64> {
    if !ast.is("__number__") {
        return None;
    }
    Some(ast.arg(0).num_value())
}

/// Used to replace currentArrayElement with currentArrayElement[0] to fix the simultaneous mapping+filtering bug.
/// Also used for macro args.
pub fn replace_function_in_ast(ast: &Ast, function_name: &str, new_ast: &Ast) -> Ast {
    if ast.is(function_name) {
        return new_ast.deep_clone();
    }
    for i in 0..ast.nb_args() {
        let replaced = replace_function_in_ast(&ast.arg(i), function_name, new_ast);
        ast.set_arg(i, replaced);
    }
    for i in 0..ast.nb_children() {
        let replaced = replace_function_in_ast(&ast.child(i), function_name, new_ast);
        ast.set_child(i, replaced);
    }
    ast.clone()
}
