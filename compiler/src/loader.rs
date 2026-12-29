use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::{Item, Program, UseDecl};
use crate::diagnostic::render_diagnostics;
use crate::lexer::Lexer;
use crate::parser::Parser;

pub struct LoadedProgram {
    pub program: Program,
    pub source_name: String,
    pub source: String,
}

pub fn load_program(entry: &Path) -> Result<LoadedProgram, i32> {
    let mut visited: HashSet<PathBuf> = HashSet::new();
    load_program_recursive(entry, &mut visited, true)
}

fn load_program_recursive(entry: &Path, visited: &mut HashSet<PathBuf>, is_entry: bool) -> Result<LoadedProgram, i32> {
    let canon = canonical(entry);
    if visited.contains(&canon) {
        let source = read_source(entry)?;
        let program = parse_source(entry, &source)?;
        return Ok(LoadedProgram {
            program,
            source_name: entry.display().to_string(),
            source,
        });
    }
    visited.insert(canon);

    let entry_source = read_source(entry)?;
    let entry_program = parse_source(entry, &entry_source)?;

    let mut merged_items: Vec<Item> = Vec::new();
    let mut merged_uses: Vec<UseDecl> = Vec::new();

    if is_entry {
        merged_uses.extend(entry_program.uses.clone());
    }

    // Load local imports first (so their definitions are available)
    for use_decl in &entry_program.uses {
        if let Some(path) = resolve_local_module(entry, &use_decl.path) {
            let dep_canon = canonical(&path);
            if visited.contains(&dep_canon) {
                continue;
            }
            let dep = load_program_recursive(&path, visited, false)?;
            for item in dep.program.items {
                match item {
                    Item::Function(f) => {
                        // Skip imported main functions to avoid conflicts.
                        if f.name == "main" && !is_entry {
                            continue;
                        }
                        merged_items.push(Item::Function(f));
                    }
                    other => merged_items.push(other),
                }
            }
        } else if is_entry {
            // keep unresolved uses (like std.io) in the merged program
            if !merged_uses.iter().any(|u| u.path == use_decl.path) {
                merged_uses.push(use_decl.clone());
            }
        }
    }

    // Then add this file's items
    for item in entry_program.items {
        merged_items.push(item);
    }

    let merged = Program {
        module: if is_entry { entry_program.module.clone() } else { None },
        uses: merged_uses,
        items: merged_items,
    };

    Ok(LoadedProgram {
        program: merged,
        source_name: entry.display().to_string(),
        source: entry_source,
    })
}

fn parse_source(file: &Path, source: &str) -> Result<Program, i32> {
    let tokens = Lexer::new(source).tokenize().map_err(|diags| {
        eprintln!("{}", render_diagnostics(&diags, &file.display().to_string(), source));
        1
    })?;

    Parser::new(tokens).parse_program().map_err(|diags| {
        eprintln!("{}", render_diagnostics(&diags, &file.display().to_string(), source));
        1
    })
}

fn read_source(file: &Path) -> Result<String, i32> {
    fs::read_to_string(file).map_err(|e| {
        eprintln!("error: failed to read '{}': {}", file.display(), e);
        1
    })
}

fn resolve_local_module(entry: &Path, path_parts: &[String]) -> Option<PathBuf> {
    if path_parts.is_empty() {
        return None;
    }

    // Skip std/known virtual modules for now.
    if path_parts.first().is_some_and(|p| p == "std") {
        return None;
    }

    let name = path_parts.last()?;
    let base = entry.parent().unwrap_or_else(|| Path::new("."));

    let candidates = [
        base.join(format!("{}.rump", name)),
        base.join(name).join("mod.rump"),
        base.join("src").join(format!("{}.rump", name)),
    ];

    for c in candidates {
        if c.exists() {
            return Some(c);
        }
    }
    None
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
