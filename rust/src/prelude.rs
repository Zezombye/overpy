//! Common imports for the ported modules: `use crate::prelude::*;`

pub use std::cell::{Cell, RefCell};
pub use crate::fxhash::{FxHashMap as HashMap, FxHashSet as HashSet};

pub use crate::global_vars::{g, DEBUG_MODE, ELEMENT_LIMIT, NUMBER_LIMIT, STR_MAX_ARGS, STR_MAX_LENGTH};
pub use crate::god_classes::{OverPyCompiler, OverPyDecompiler};
pub use crate::js;
pub use crate::json::{Json, JsonMap, OrderedMap};
pub use crate::regex::Regex;
pub use crate::types::*;
pub use crate::utils::ast::{Ast, RuleAttributes};
pub use crate::utils::logging::{opy_error, OpyError, OpyResult};
