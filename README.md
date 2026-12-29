# RUMP

RUMP is a new programming language project focused on building a fast, explicit, and AI-friendly systems language.

The goal is to make a language that feels simpler than Rust, compiles to native code, and stays practical for real work across systems programming, general-purpose software, scripting, data/ML infrastructure, embedded, web backends, and OS/kernel development.

## Project Goals

- Native AOT compilation
- Strong performance across runtime, compile time, and developer iteration
- Small, consistent grammar with explicit semantics
- Static typing with clear, predictable behavior
- First-class C and OS interoperability
- A complete toolchain over time (compiler, formatter, LSP, package manager, test runner, REPL, docs)

## Design Direction

RUMP is being designed around a few core ideas:

- **One clear way** to write common patterns
- **Explicit over implicit** behavior
- **Deterministic memory model** by default (ownership + simple borrowing + arenas/regions, no default GC)
- **Structured diagnostics** and tooling-friendly outputs (AST/diagnostics)
- **Low-level control when needed** through explicit `unsafe` and C ABI interop

## Planned Targets (Initial)

- Platforms: Windows x86_64, Linux x86_64
- Primary focus: native systems and general-purpose development

## Repository Layout

```text
RUMP/
  docs/        # design notes and specifications
  compiler/    # bootstrap compiler (planned)
  stdlib/      # standard library (planned)
  tools/       # formatter, LSP, package manager (planned)
  examples/    # sample RUMP programs
  benchmarks/  # benchmark suites and results
  tests/       # compiler and language tests
```

## Roadmap

- **Phase 0**: design baseline and core specification
- **Phase 1**: bootstrap compiler MVP (`build`/`run`, hello world, fibonacci)
- **Phase 2**: core language features (enums, pattern matching, modules, generics)
- **Phase 3**: systems features (ownership/borrow checks, arenas, C FFI, freestanding)
- **Phase 4**: full toolchain (package manager, tests, LSP, REPL, docs)
- **Phase 5**: optimization, broader stdlib, stabilization, self-hosting

## Status

Phase 0 is complete (design baseline + core spec v0 + bootstrap compiler MVP).

Phase 1 is in progress (language features, type checking, and codegen improvements).

## License

MIT. See [`LICENSE`](LICENSE).
