//! Port of src/cli.ts: the OverPy command-line interface.
//!
//! The TS CLI loads the bundled OverPy module at runtime (`loadOverpy()`: './overpy_standalone' or './overpy');
//! the Rust CLI is statically linked against the `overpy` library crate, so there is nothing to load.

use std::io::{IsTerminal, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

/// Small-object allocator, faster than the system one for the compiler's allocation pattern (see allocator.rs).
#[global_allocator]
static ALLOCATOR: overpy::allocator::OverpyAllocator = overpy::allocator::OverpyAllocator;

use overpy::decompiler::decompiler::{decompile_all_rules, DecompileOptions};
use overpy::utils::file::node_fs_error_message;
use overpy::utils::logging::OpyError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Compile,
    Decompile,
}

struct ParsedArgs {
    command: Option<Command>,
    help: bool,
    version: bool,
    input_path: Option<String>,
    output_path: Option<String>,
    language: String,
    root_path: Option<String>,
    main_file_name: Option<String>,
    ignore_variable_index: bool,
    ignore_subroutine_index: bool,
}

const HELP_TEXT: &str = "OverPy CLI

Usage:
  overpy <command> [inputPath] [options]

Commands:
  compile      Compile OverPy code to Workshop code
  decompile    Decompile Workshop code to OverPy code

Options:
  -i, --input <path>           Input file path
  -o, --output <path>          Output file path
  -l, --language <lang>        Workshop language (default: en-US)
  --root <path>                Root path for compile imports
  --main-file <name>           Main file name for compile
  --ignore-variable-index      Omit variable indexes in decompile output
  --ignore-subroutine-index    Omit subroutine indexes in decompile output
  -h, --help                   Show help
  -V, --version                Show package version

Examples:
  overpy compile -i script.opy -o script.txt
  cat script.opy | overpy compile > script.txt
  overpy decompile -i workshop.txt -o script.opy
  cat workshop.txt | overpy decompile --ignore-variable-index > script.opy
";

/// `process.stdout.write(content)`
fn write_stdout(content: &str) -> Result<(), String> {
    let mut stdout = std::io::stdout();
    stdout.write_all(content.as_bytes()).map_err(|e| format!("Could not write to stdout: {}", e))?;
    stdout.flush().map_err(|e| format!("Could not write to stdout: {}", e))
}

/// `process.stderr.write(content)`
fn write_stderr(content: &str) {
    eprint!("{}", content);
}

fn print_help() -> Result<(), String> {
    write_stdout(HELP_TEXT)
}

fn get_version() -> String {
    //package.json version (mirrored by Cargo.toml)
    env!("CARGO_PKG_VERSION").to_string()
}

fn is_option(value: &str) -> bool {
    value.starts_with('-')
}

fn consume_value(args: &[String], index: usize, option_name: &str) -> Result<String, String> {
    match args.get(index + 1) {
        // !value || isOption(value)
        Some(value) if !value.is_empty() && !is_option(value) => Ok(value.clone()),
        _ => Err(format!("Missing value for {}", option_name)),
    }
}

/// JS truthiness of an optional string (`!value` is true for undefined and "").
fn is_falsy(value: &Option<String>) -> bool {
    value.as_deref().map_or(true, |v| v.is_empty())
}

fn parse_args(argv: &[String]) -> Result<ParsedArgs, String> {
    let mut parsed = ParsedArgs {
        command: None,
        help: false,
        version: false,
        input_path: None,
        output_path: None,
        language: "en-US".to_string(),
        root_path: None,
        main_file_name: None,
        ignore_variable_index: false,
        ignore_subroutine_index: false,
    };

    let mut args: Vec<String> = argv.to_vec();

    if args.is_empty() {
        parsed.help = true;
        return Ok(parsed);
    }

    for flag in args.iter() {
        if flag == "-h" || flag == "--help" {
            parsed.help = true;
        }
        if flag == "-V" || flag == "--version" {
            parsed.version = true;
        }
    }

    if parsed.help || parsed.version {
        return Ok(parsed);
    }

    let command = args.remove(0);
    parsed.command = match command.as_str() {
        "compile" => Some(Command::Compile),
        "decompile" => Some(Command::Decompile),
        _ => return Err(format!("Unknown command '{}'. Expected 'compile' or 'decompile'.", command)),
    };

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-i" || arg == "--input" {
            parsed.input_path = Some(consume_value(&args, i, arg)?);
            i += 1;
        } else if arg == "-o" || arg == "--output" {
            parsed.output_path = Some(consume_value(&args, i, arg)?);
            i += 1;
        } else if arg == "-l" || arg == "--language" {
            parsed.language = consume_value(&args, i, arg)?;
            i += 1;
        } else if arg == "--root" {
            parsed.root_path = Some(consume_value(&args, i, arg)?);
            i += 1;
        } else if arg == "--main-file" {
            parsed.main_file_name = Some(consume_value(&args, i, arg)?);
            i += 1;
        } else if arg == "--ignore-variable-index" {
            parsed.ignore_variable_index = true;
        } else if arg == "--ignore-subroutine-index" {
            parsed.ignore_subroutine_index = true;
        } else if !is_option(arg) && is_falsy(&parsed.input_path) {
            parsed.input_path = Some(arg.to_string());
        } else if !is_option(arg) && !is_falsy(&parsed.input_path) {
            return Err(format!("Unexpected extra positional argument '{}'.", arg));
        } else {
            return Err(format!("Unknown option '{}'.", arg));
        }
        i += 1;
    }

    Ok(parsed)
}

fn read_stdin() -> Result<String, String> {
    let mut chunks: Vec<u8> = Vec::new();
    std::io::stdin().read_to_end(&mut chunks).map_err(|e| format!("Could not read stdin: {}", e))?;
    //Buffer.toString("utf8"): invalid sequences become U+FFFD
    Ok(String::from_utf8_lossy(&chunks).into_owned())
}

/// `path.resolve(p)`: makes the path absolute (relative to the current directory) and normalizes it ("." and ".." components, trailing separators).
fn resolve(p: &str) -> Result<String, String> {
    let cwd = std::env::current_dir().map_err(|e| format!("Could not get the current directory: {}", e))?;
    let joined = cwd.join(p);
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                //Popping at the root does nothing, like path.resolve("/..") = "/"
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    Ok(normalized.to_string_lossy().into_owned())
}

/// `process.cwd()`
fn current_dir_string() -> Result<String, String> {
    let cwd = std::env::current_dir().map_err(|e| format!("Could not get the current directory: {}", e))?;
    Ok(cwd.to_string_lossy().into_owned())
}

/// `path.dirname(p)` for an absolute, normalized path.
fn dirname(p: &str) -> String {
    match Path::new(p).parent() {
        Some(parent) => parent.to_string_lossy().into_owned(),
        //The root is its own dirname
        None => p.to_string(),
    }
}

/// `path.basename(p)` for an absolute, normalized path ("" for the root).
fn basename(p: &str) -> String {
    match Path::new(p).file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => String::new(),
    }
}

struct Input {
    content: String,
    absolute_path: String,
    from_file: bool,
}

fn load_input(input_path: Option<&str>) -> Result<Input, String> {
    if let Some(input_path) = input_path.filter(|p| !p.is_empty()) {
        let absolute = resolve(input_path)?;
        //readFile(absolute, "utf8")
        let bytes = std::fs::read(&absolute).map_err(|e| node_fs_error_message(&e, "open", &absolute))?;
        let content = String::from_utf8_lossy(&bytes).into_owned();
        return Ok(Input { content, absolute_path: absolute, from_file: true });
    }

    if !std::io::stdin().is_terminal() {
        let content = read_stdin()?;
        return Ok(Input { content, absolute_path: String::new(), from_file: false });
    }

    Ok(Input { content: String::new(), absolute_path: String::new(), from_file: false })
}

fn write_output(content: &str, output_path: Option<&str>) -> Result<(), String> {
    if let Some(output_path) = output_path.filter(|p| !p.is_empty()) {
        let absolute = resolve(output_path)?;
        std::fs::write(&absolute, content).map_err(|e| node_fs_error_message(&e, "open", &absolute))?;
        return Ok(());
    }
    write_stdout(content)
}

/// Returns the exit code, or the message of the error (printed as "Error: <message>" with exit code 1).
fn run() -> Result<u8, String> {
    //Node: process.argv.slice(2). Non-Unicode arguments are decoded lossily, as Node does.
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let parsed = parse_args(&argv)?;

    if parsed.version {
        write_stdout(&format!("{}\n", get_version()))?;
        return Ok(0);
    }

    let command = match parsed.command {
        Some(command) if !parsed.help => command,
        _ => {
            print_help()?;
            return Ok(0);
        }
    };

    let input = load_input(parsed.input_path.as_deref())?;
    if input.content.is_empty() {
        write_stderr("No input provided. Use --input/-i, positional inputPath, or pipe via stdin.\n\n");
        print_help()?;
        return Ok(2);
    }

    //await overpy.readyPromise: loads the data tables (postInitialLoad) and initializes the JS runtime.
    overpy::global_vars::g();
    overpy::quickjs::initialize_quick_js_runtime();

    if command == Command::Compile {
        let root_path = match &parsed.root_path {
            Some(root_path) => root_path.clone(),
            None => {
                if input.from_file {
                    dirname(&input.absolute_path)
                } else {
                    current_dir_string()?
                }
            }
        };
        let main_file_name = match &parsed.main_file_name {
            Some(main_file_name) => main_file_name.clone(),
            None => {
                if input.from_file {
                    basename(&input.absolute_path)
                } else {
                    "stdin.opy".to_string()
                }
            }
        };

        let result = overpy::compile(&input.content, &parsed.language, &root_path, &main_file_name).map_err(|e: OpyError| e.message)?;

        for warning in result.encountered_warnings.iter() {
            write_stderr(&format!("Warning: {}\n", warning.message));
        }

        write_output(&result.result, parsed.output_path.as_deref())?;
        return Ok(0);
    }

    let options = DecompileOptions {
        ignore_variable_index: parsed.ignore_variable_index,
        ignore_subroutine_index: parsed.ignore_subroutine_index,
        declare_unknown_names: false,
    };
    let decompiled = decompile_all_rules(&input.content, &parsed.language, options).map_err(|e: OpyError| e.message)?;

    write_output(&decompiled, parsed.output_path.as_deref())?;
    Ok(0)
}

fn main() -> ExitCode {
    //The TS CLI catches every error (including internal ones) and prints "Error: <message>" with exit code 1.
    //Internal errors (Rust panics) are also reported by the default panic hook, with their location.
    match panic::catch_unwind(AssertUnwindSafe(run)) {
        Ok(Ok(exit_code)) => ExitCode::from(exit_code),
        Ok(Err(message)) => {
            write_stderr(&format!("Error: {}\n", message));
            ExitCode::from(1)
        }
        Err(payload) => {
            let message = if let Some(s) = payload.downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "Unknown internal error".to_string()
            };
            write_stderr(&format!("Error: {}\n", message));
            ExitCode::from(1)
        }
    }
}
