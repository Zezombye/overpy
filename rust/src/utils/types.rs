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

//! Port of src/utils/types.ts.

use crate::prelude::*;

/// `parseInt(str)` (no radix)
fn js_parse_int(s: &str) -> f64 {
    js::parse_int(s, 0)
}

const VECTOR_TYPE_NAMES: [&str; 4] = ["Vector", "Direction", "Position", "Velocity"];

fn is_vector_type_name(name: &str) -> bool {
    VECTOR_TYPE_NAMES.contains(&name)
}

impl OverPyCompiler {
    /// Whether the `receivedType` is suitable to be used in places where `expectedType` is desired.
    ///
    /// A type is suitable if each type of the receivedType is suitable for any of the types in expectedType.
    /// Eg: ["unsigned float", "Vector"] is suitable for ["float", "Direction"].
    /// However ["float", "Vector"] is not suitable for ["float"].
    ///
    /// A type is defined as "suitable" if it is the type, or a child type, of expectedType.
    /// Eg: "float" is suitable for "Object". However "Object" is not suitable for "float".
    /// Moreover, {Array: "Player"} is not suitable for "Array".
    ///
    /// The special "Value" type is suitable for any child type of object or array.
    pub fn is_type_suitable(&self, expected_type: &Type, received_type: &Type, value_type_is_suitable: bool) -> OpyResult<bool> {
        //Fast path for the most common case (both types are plain strings, and neither is the special "Value" type)
        if let (Type::Name(expected), Type::Name(received)) = (expected_type, received_type) {
            if &**expected != "Variable" && &**expected != "Value" && &**received != "Value" {
                let suitable_types = match g().type_matrix_sets.get(&**expected) {
                    Some(s) => s,
                    None => return Err(self.error(&format!("Unhandled type '{}'", expected), None)),
                };
                return Ok(suitable_types.contains(&**received));
            }
        }

        if let Type::Union(received_types) = received_type {
            //Check if each of the received type is valid for the expected type.
            for x in received_types.iter() {
                if !self.is_type_suitable(expected_type, x, value_type_is_suitable)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }

        if let Type::Union(expected_types) = expected_type {
            //Check if the received type is valid for any of the expected types.
            for x in expected_types.iter() {
                if self.is_type_suitable(x, received_type, value_type_is_suitable)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }

        match received_type {
            Type::Name(received) => match expected_type {
                Type::Name(expected) => {
                    //Do not check for type "Variable". Functions with such a type are checked manually.
                    if &**expected == "Variable" {
                        return Ok(true);
                    }
                    //Handle the special "value" type.
                    if &**received == "Value" && value_type_is_suitable {
                        return Ok(&**expected == "Value" || &**expected == "Array" || g().type_matrix_sets["Object"].contains(&**expected));
                    } else if &**expected == "Value" && value_type_is_suitable {
                        return Ok(&**received == "Array" || g().type_matrix_sets["Object"].contains(&**received));
                    } else {
                        //The most simple case: both types are string. Simply use the type matrix to see if the received type is a child (or the type itself) of the expected type.
                        let suitable_types = match g().type_matrix_sets.get(&**expected) {
                            Some(s) => s,
                            None => return Err(self.error(&format!("Unhandled type '{}'", expected), None)),
                        };
                        return Ok(suitable_types.contains(&**received));
                    }
                }
                Type::Obj(expected_type_name, _) => {
                    if &**expected_type_name == "Array" {
                        //The only string type that would be suitable for Array is the special "value" type.
                        return Ok(&**received == "Value" && value_type_is_suitable);
                    } else if is_vector_type_name(expected_type_name) {
                        return self.is_type_suitable(&Type::Name(expected_type_name.clone()), received_type, true);
                    }
                }
                Type::Union(_) => {}
            },
            Type::Obj(received_type_name, received_inner) => {
                if &**received_type_name == "Array" {
                    match expected_type {
                        Type::Name(expected) => {
                            //The only string type that is suitable for an array is "Array".
                            return Ok(&**expected == "Array");
                        }
                        Type::Obj(expected_type_name, expected_inner) => {
                            if &**expected_type_name == "Array" {
                                return self.is_type_suitable(expected_inner, received_inner, true);
                            } else if is_vector_type_name(expected_type_name) {
                                //An array cannot be suitable for a vector
                                return Ok(false);
                            }
                        }
                        Type::Union(_) => {}
                    }
                } else if is_vector_type_name(received_type_name) {
                    if expected_type.as_name().is_some() && !matches!(**received_inner, Type::Name(_)) {
                        //The default type for vectors is float.
                        if !self.is_type_suitable(expected_type, &Type::Name(received_type_name.clone()), true)? {
                            return Ok(false);
                        }
                        let components = match &**received_inner {
                            Type::Union(components) => components,
                            other => panic!("TypeError: the component types of vector type '{}' are not an array: {}", received_type_name, other.to_json().stringify()),
                        };
                        let float_type = Type::name("float");
                        for x in components.iter() {
                            if !self.is_type_suitable(&float_type, x, true)? {
                                return Ok(false);
                            }
                        }
                        return Ok(true);
                    } else if let Type::Obj(expected_type_name, expected_inner) = expected_type {
                        if &**expected_type_name == "Array" {
                            //An vector cannot be suitable for a array
                            return Ok(false);
                        } else if is_vector_type_name(expected_type_name) {
                            if self.is_type_suitable(&Type::Name(expected_type_name.clone()), &Type::Name(received_type_name.clone()), true)? {
                                let expected_components = expected_inner.as_list().unwrap_or_else(|| panic!("The component types of vector type '{}' are not an array", expected_type_name));
                                let received_components = received_inner.as_list().unwrap_or_else(|| panic!("The component types of vector type '{}' are not an array", received_type_name));
                                if expected_components.len() != received_components.len() {
                                    return Ok(false);
                                } else {
                                    for i in 0..expected_components.len() {
                                        if !self.is_type_suitable(&expected_components[i], &received_components[i], true)? {
                                            return Ok(false);
                                        }
                                    }
                                    return Ok(true);
                                }
                            } else {
                                return Ok(false);
                            }
                        }
                    }
                }
            }
            Type::Union(_) => {}
        }

        Err(self.error(&format!("Unhandled expected type '{}' or received type '{}'", expected_type.to_json().stringify(), received_type.to_json().stringify()), None))
    }

    pub fn parse_type(&self, tokens: &[Token]) -> OpyResult<Ast> {
        if tokens.is_empty() {
            return Err(self.error("Content is empty (expected a type)", None));
        }
        /*if (!Object.keys(typeMatrix).includes(tokens[0].text)) {
            // This used to be an error, but considering the above condition was previously
            // bugged to never fire, and doing the correct checking actually results in
            // Workshop setting enums
            this.warn("w_type_check", "Expected a type, but got '" + tokens[0].text + "'");
        }*/
        let len = tokens.len();
        if len == 1 {
            return self.ast(&tokens[0].text, Vec::new(), Vec::new(), Some(Type::name("Type")));
        }

        if len >= 3 && tokens[len - 2].text == "[" && tokens[len - 1].text == "]" {
            let inner = self.parse_type(&tokens[..len - 2])?;
            return self.ast("Array", vec![inner], Vec::new(), Some(Type::name("Type")));
        }

        if tokens[0].text == "unsigned" || tokens[0].text == "signed" {
            if tokens[1].text != "int" && tokens[1].text != "float" {
                return Err(self.error(&format!("Expected 'int' or 'float' after '{}', but got '{}'", tokens[0].text, tokens[1].text), None));
            }
            if len != 2 {
                return Err(self.error(&format!("Expected end of type after '{} {}', but got '{}'", tokens[0].text, tokens[1].text, tokens[2].text), None));
            }
            return self.ast(&format!("{} {}", tokens[0].text, tokens[1].text), Vec::new(), Vec::new(), Some(Type::name("Type")));
        }

        if tokens[1].text != "<" && tokens[1].text != "[" {
            return Err(self.error(&format!("Expected '[' after '{}', but got '{}'", tokens[0].text, tokens[1].text), None));
        }
        if tokens[len - 1].text != ">" && tokens[len - 1].text != "]" {
            return Err(self.error(&format!("Expected ']' at end of type, but got '{}'", tokens[len - 1].text), None));
        }

        if tokens[0].text != "int" && tokens[0].text != "float" && tokens[0].text != "enum" {
            return Err(self.error(&format!("Expected 'int', 'float' or 'enum' before '[', but got '{}'", tokens[0].text), None));
        }

        //At this point there are at least 3 tokens (with 2 tokens, tokens[1] cannot be both an opening and a closing bracket).
        let type_params = &tokens[2..len - 1];

        if tokens[0].text == "int" || tokens[0].text == "float" {
            //There should be a ":" delimiter.
            let token_min_and_max = self.split_tokens(type_params, ":", true, false)?;
            if token_min_and_max.len() != 2 {
                return Err(self.error(&format!("Expected one ':' in parameters for '{}'", tokens[0].text), None));
            }
            let token_min = &token_min_and_max[0];
            let token_max = &token_min_and_max[1];
            let joined_text = |toks: &[Token]| toks.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join("");
            let min = if token_min.is_empty() {
                -9999999999999.0
            } else if tokens[0].text == "int" {
                js_parse_int(&joined_text(token_min.as_slice()))
            } else {
                js::parse_float(&joined_text(token_min.as_slice()))
            };
            let max = if token_max.is_empty() {
                9999999999999.0
            } else if tokens[0].text == "int" {
                js_parse_int(&joined_text(token_max.as_slice()))
            } else {
                js::parse_float(&joined_text(token_max.as_slice()))
            };

            if min > max {
                return Err(self.error(&format!("Minimum for type '{}' ({}) is higher than maximum ({})", tokens[0].text, js::num_to_str(min), js::num_to_str(max)), None));
            }

            let args = vec![self.get_ast_for_number(min), self.get_ast_for_number(max)];
            return self.ast(&tokens[0].text, args, Vec::new(), Some(Type::name("Type")));
        } else if tokens[0].text == "enum" {
            let mut enum_members = self.split_tokens(type_params, ",", true, false)?;

            //JS: enumMembers[enumMembers.length - 1].length throws a TypeError if there are no members
            if enum_members.last().expect("TypeError: Cannot read properties of undefined (reading 'length') (parseType, enum without members)").is_empty() {
                enum_members.pop();
            }
            if enum_members.is_empty() {
                return Err(self.error("Cannot declare an enum without specifying values", None));
            }
            let args: Vec<Ast> = enum_members.iter().map(|x| self.parse(x, None)).collect::<OpyResult<Vec<_>>>()?;
            return self.ast("__enumType__", args, Vec::new(), Some(Type::name("Type")));
        }

        //JSON.stringify(tokens)
        let tokens_json = Json::Array(tokens.iter().map(|x| {
            let mut obj = Json::new_object();
            obj.set("text", Json::String(x.text.to_string()));
            obj
        }).collect());
        Err(self.error(&format!("Failed to parse tokens {} as type", tokens_json.stringify()), None))
    }
}
