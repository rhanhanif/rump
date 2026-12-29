mod ast;
mod checker;
mod codegen_c;
mod diagnostic;
mod interp;
mod lexer;
mod parser;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use checker::Checker;
use codegen_c::CCodegen;
use diagnostic::render_diagnostics;
use interp::Interpreter;
use lexer::Lexer;
use parser::Parser;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_help();
        process::exit(1);
    }

    let command = args[1].as_str();
    let rest = &args[2..];

    let result = match command {
        "run" => cmd_run(rest),
        "build" => cmd_build(rest),
        "check" => cmd_check(rest),
        "version" | "--version" | "-v" => {
            println!("rump {}", VERSION);
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        _ => {
            eprintln!("error: unknown command '{}'\n", command);
            print_help();
            Err(1)
        }
    };

    if let Err(code) = result {
        process::exit(code);
    }
}

fn cmd_run(args: &[String]) -> Result<(), i32> {
    let file = require_file_arg(args, "run")?;
    let source = read_source(&file)?;
    let program = parse_and_check(&file, &source)?;

    let mut interpreter = Interpreter::new(&program).map_err(|d| {
        eprintln!("{}", d.render(&file.display().to_string(), &source));
        1
    })?;

    let exit_code = interpreter.run_main().map_err(|d| {
        eprintln!("{}", d.render(&file.display().to_string(), &source));
        1
    })?;

    if exit_code != 0 {
        // For `run`, propagate non-zero as process exit code.
        return Err(exit_code);
    }
    Ok(())
}

fn cmd_build(args: &[String]) -> Result<(), i32> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut emit_c = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("error: -o requires an output path");
                    return Err(1);
                }
                output = Some(PathBuf::from(&args[i]));
            }
            "--emit-c" => {
                emit_c = true;
            }
            "--help" | "-h" => {
                print_build_help();
                return Ok(());
            }
            other if other.starts_with('-') => {
                eprintln!("error: unknown option '{}'", other);
                return Err(1);
            }
            _ => {
                if input.is_some() {
                    eprintln!("error: multiple input files are not supported yet");
                    return Err(1);
                }
                input = Some(PathBuf::from(&args[i]));
            }
        }
        i += 1;
    }

    let file = input.ok_or_else(|| {
        eprintln!("error: missing input file\n");
        print_build_help();
        1
    })?;

    let source = read_source(&file)?;
    let program = parse_and_check(&file, &source)?;

    let c_source = CCodegen::new(&program).generate(&program).map_err(|d| {
        eprintln!("{}", d.render(&file.display().to_string(), &source));
        1
    })?;

    let c_path = output
        .as_ref()
        .map(|p| p.with_extension("c"))
        .unwrap_or_else(|| file.with_extension("c"));

    fs::write(&c_path, &c_source).map_err(|e| {
        eprintln!("error: failed to write '{}': {}", c_path.display(), e);
        1
    })?;

    if emit_c {
        println!("Generated C: {}", c_path.display());
        return Ok(());
    }

    let exe_path = output.unwrap_or_else(|| default_output_path(&file));
    let compiler = find_c_compiler();

    if let Some(cc) = compiler {
        let mut cmd = Command::new(&cc);
        cmd.arg(&c_path).arg("-O2").arg("-o").arg(&exe_path);

        // Some Windows toolchains (e.g. MSYS2) need their bin directory on PATH.
        if let Some(parent) = Path::new(&cc).parent() {
            let mut paths = vec![parent.to_path_buf()];
            if let Some(existing) = env::var_os("PATH") {
                paths.extend(env::split_paths(&existing));
            }
            if let Ok(joined) = env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
        }

        let status = cmd.status().map_err(|e| {
            eprintln!("error: failed to run C compiler '{}': {}", cc, e);
            1
        })?;

        if !status.success() {
            eprintln!("error: C compiler failed (exit code: {:?})", status.code());
            eprintln!("note: generated C source was kept at '{}'", c_path.display());
            return Err(1);
        }

        println!("Built: {}", exe_path.display());
        Ok(())
    } else {
        eprintln!("warning: no C compiler found (tried: cc, gcc, clang)");
        eprintln!("note: generated C source at '{}'", c_path.display());
        eprintln!("note: compile manually, for example: cc {} -O2 -o {}", c_path.display(), exe_path.display());
        Ok(())
    }
}

fn cmd_check(args: &[String]) -> Result<(), i32> {
    let file = require_file_arg(args, "check")?;
    let source = read_source(&file)?;
    let _program = parse_and_check(&file, &source)?;
    println!("ok: {}", file.display());
    Ok(())
}

fn parse_and_check(file: &Path, source: &str) -> Result<ast::Program, i32> {
    let tokens = Lexer::new(source).tokenize().map_err(|diags| {
        eprintln!("{}", render_diagnostics(&diags, &file.display().to_string(), source));
        1
    })?;

    let program = Parser::new(tokens).parse_program().map_err(|diags| {
        eprintln!("{}", render_diagnostics(&diags, &file.display().to_string(), source));
        1
    })?;

    Checker::new().check(&program).map_err(|diags| {
        eprintln!("{}", render_diagnostics(&diags, &file.display().to_string(), source));
        1
    })?;

    Ok(program)
}

fn require_file_arg(args: &[String], cmd: &str) -> Result<PathBuf, i32> {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        match cmd {
            "run" => print_run_help(),
            "check" => print_check_help(),
            _ => print_help(),
        }
        if args.is_empty() {
            eprintln!("\nerror: missing input file");
            return Err(1);
        }
        return Err(0);
    }

    if args.len() > 1 {
        eprintln!("error: multiple input files are not supported yet");
        return Err(1);
    }

    Ok(PathBuf::from(&args[0]))
}

fn read_source(file: &Path) -> Result<String, i32> {
    fs::read_to_string(file).map_err(|e| {
        eprintln!("error: failed to read '{}': {}", file.display(), e);
        1
    })
}

fn default_output_path(input: &Path) -> PathBuf {
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("output");
    if cfg!(windows) {
        PathBuf::from(format!("{}.exe", stem))
    } else {
        PathBuf::from(stem)
    }
}

fn find_c_compiler() -> Option<String> {
    let candidates = if cfg!(windows) {
        vec!["clang", "gcc", "cc"]
    } else {
        vec!["cc", "clang", "gcc"]
    };

    for name in &candidates {
        if Command::new(name).arg("--version").output().is_ok() {
            return Some((*name).to_string());
        }
    }

    if cfg!(windows) {
        let common_paths = [
            "C:\\msys64\\ucrt64\\bin\\gcc.exe",
            "C:\\msys64\\mingw64\\bin\\gcc.exe",
            "C:\\msys64\\clang64\\bin\\clang.exe",
        ];
        for path in common_paths {
            if Path::new(path).exists() {
                return Some(path.to_string());
            }
        }
    }

    None
}

fn print_help() {
    println!("RUMP compiler (bootstrap)");
    println!();
    println!("Usage:");
    println!("  rump <command> [options]");
    println!();
    println!("Commands:");
    println!("  run <file.rump>                 Run a RUMP source file");
    println!("  build <file.rump> [-o <out>]    Build a native executable (C backend)");
    println!("  check <file.rump>               Parse and type-check a source file");
    println!("  version                         Show compiler version");
    println!("  help                            Show this help");
    println!();
    println!("Examples:");
    println!("  rump run examples/hello.rump");
    println!("  rump build examples/fibonacci.rump -o fib");
    println!("  rump check examples/fibonacci.rump");
}

fn print_run_help() {
    println!("Usage: rump run <file.rump>");
}

fn print_build_help() {
    println!("Usage: rump build <file.rump> [-o <output>] [--emit-c]");
}

fn print_check_help() {
    println!("Usage: rump check <file.rump>");
}
