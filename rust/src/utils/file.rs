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

//! Port of src/utils/file.ts (Node variant: std::fs; paths are strings with "/" separators, as in the TS code).
//! The browser variant ("Cannot import files in browsers") does not apply to the Rust port.

use std::io::ErrorKind;

use crate::prelude::*;
use crate::utils::logging::debug;

thread_local! {
    /// Content of files that override the files on disk (eg unsaved documents of an editor), keyed by path. None = empty overlay.
    static FILE_CONTENT_OVERLAY: RefCell<Option<HashMap<String, String>>> = RefCell::new(None);
}

pub fn set_file_content_overlay(overlay: HashMap<String, String>) {
    FILE_CONTENT_OVERLAY.with(|o| *o.borrow_mut() = Some(overlay));
}

/// Resolves `path` (with "/" separators) against the overlay, like `getFilePaths` does against the disk:
/// - `Some(vec![path])` if the overlay has a file at this exact path;
/// - `Some(sorted .opy files directly inside it)` if `path` ends with "/" and the overlay has files under it
///   (an empty vec means the directory exists but has no .opy file);
/// - `None` if the overlay knows nothing about this path.
fn get_overlay_file_paths(path: &str) -> Option<Vec<String>> {
    FILE_CONTENT_OVERLAY.with(|o| {
        let overlay = o.borrow();
        let overlay = overlay.as_ref()?;
        if overlay.contains_key(path) {
            return Some(vec![path.to_string()]);
        }
        let dir = if path.ends_with('/') { path.to_string() } else { format!("{}/", path) };
        let in_dir: Vec<&String> = overlay.keys().filter(|k| k.starts_with(&dir)).collect();
        if in_dir.is_empty() || !path.ends_with('/') {
            //TS only lists directories given with a trailing slash ("pathStr + f.name"); keep that requirement.
            return None;
        }
        let mut files: Vec<String> = in_dir
            .into_iter()
            .filter(|k| !k[dir.len()..].contains('/') && k.to_lowercase().ends_with(".opy"))
            .cloned()
            .collect();
        js::sort_strings(&mut files);
        Some(files)
    })
}

/// Formats an I/O error like Node.js does (eg "ENOENT: no such file or directory, open 'path'"), as the TS code shows Node's errors.
/// Errors without a well-known Node code use Rust's description.
pub fn node_fs_error_message(err: &std::io::Error, syscall: &str, path: &str) -> String {
    let description = match err.kind() {
        ErrorKind::NotFound => "ENOENT: no such file or directory".to_string(),
        ErrorKind::PermissionDenied => "EACCES: permission denied".to_string(),
        ErrorKind::AlreadyExists => "EEXIST: file already exists".to_string(),
        _ => err.to_string(),
    };
    //Node shows the path with backslashes on Windows
    let path = if cfg!(windows) { path.replace('/', "\\") } else { path.to_string() };
    format!("{}, {} '{}'", description, syscall, path)
}

impl OverPyCompiler {
    /// `path.parse(filename).base`: the last portion of the path, ignoring trailing separators.
    /// As with Node's `path` module, backslashes (and drive letters) are only handled on Windows.
    pub fn get_filename_from_path(&self, filename: &str) -> String {
        let is_separator = |c: char| c == '/' || (cfg!(windows) && c == '\\');
        let mut path = filename;
        if cfg!(windows) {
            let bytes = path.as_bytes();
            if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                path = &path[2..];
            }
        }
        let trimmed = path.trim_end_matches(is_separator);
        match trimmed.rfind(is_separator) {
            Some(i) => trimmed[i + 1..].to_string(),
            None => trimmed.to_string(),
        }
    }

    pub fn get_file_paths(&self, path_str: &str, base_path: &str) -> OpyResult<Vec<String>> {
        let mut base_path = base_path.to_string();
        //console.log("basePath = " + basePath);
        if !base_path.ends_with('/') {
            let parts: Vec<&str> = base_path.split('/').collect();
            base_path = parts[..parts.len() - 1].join("/") + "/";
        }
        let mut path_str = js::trim(path_str).to_string();
        debug(&format!("path str = {}", path_str));
        path_str = self.unescape_string(&path_str, false)?;

        //convert backslashes to normal slashes
        path_str = path_str.replace('\\', "/");
        debug(&format!("Path str is now '{}'", path_str));

        //Determine if the path is relative
        let bytes = path_str.as_bytes();
        let is_absolute = path_str.starts_with('/') || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':');
        if !is_absolute {
            //relative path
            path_str = format!("{}{}", base_path, path_str);
        }

        //fs.lstatSync throws a (non-OverPy) Node error if the path does not exist; it is raised with the same message, without file stack.
        let metadata = match std::fs::symlink_metadata(&path_str) {
            Ok(metadata) => metadata,
            Err(e) => {
                //Rust port addition: when the path is not on disk (always the case in the WebAssembly build, which has no
                //file system), resolve it from the file content overlay, which then acts as a virtual file system.
                if let Some(overlay_files) = get_overlay_file_paths(&path_str) {
                    if overlay_files.is_empty() {
                        return Err(self.error(&format!("The directory '{}' does not have any .opy files.", path_str), None));
                    }
                    return Ok(overlay_files);
                }
                return Err(opy_error(&node_fs_error_message(&e, "lstat", &path_str), None));
            }
        };
        let mut matching_files: Vec<String> = Vec::new();
        if metadata.is_dir() {
            //withFileTypes avoids a stat syscall per file
            let entries = match std::fs::read_dir(&path_str) {
                Ok(entries) => entries,
                Err(e) => return Err(opy_error(&node_fs_error_message(&e, "scandir", &path_str), None)),
            };
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => return Err(opy_error(&node_fs_error_message(&e, "scandir", &path_str), None)),
                };
                //Like Dirent.isFile(), DirEntry::file_type() does not follow symlinks.
                let file_type = match entry.file_type() {
                    Ok(file_type) => file_type,
                    Err(e) => return Err(opy_error(&node_fs_error_message(&e, "scandir", &path_str), None)),
                };
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.to_lowercase().ends_with(".opy") && file_type.is_file() {
                    matching_files.push(format!("{}{}", path_str, name));
                }
            }
            if matching_files.is_empty() {
                return Err(self.error(&format!("The directory '{}' does not have any .opy files.", path_str), None));
            }
        } else {
            matching_files = vec![path_str];
        }
        //JS default sort (UTF-16 code unit order)
        js::sort_strings(&mut matching_files);
        Ok(matching_files)
    }

    pub fn get_file_content(&self, path: &str) -> OpyResult<String> {
        if path.ends_with(".opy") && self.imported_files.borrow().iter().any(|x| x == path) {
            self.warn("w_already_imported", &format!("The file '{}' was already imported and will not be imported again.", path), None);
            return Ok(String::new());
        }

        let overlay_content = FILE_CONTENT_OVERLAY.with(|o| o.borrow().as_ref().and_then(|overlay| overlay.get(path).cloned()));
        if let Some(overlay_content) = overlay_content {
            self.imported_files.borrow_mut().push(path.to_string());
            return Ok(overlay_content + "\n");
        }

        self.imported_files.borrow_mut().push(path.to_string());
        match std::fs::read(path) {
            //Buffer + "\n": the buffer is decoded as UTF-8 (invalid sequences become U+FFFD)
            Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned() + "\n"),
            //throw this.error(e): String(e) is "Error: <message>"
            Err(e) => Err(self.error(&format!("Error: {}", node_fs_error_message(&e, "open", path)), None)),
        }
    }
}
