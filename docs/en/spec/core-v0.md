# RUMP Core Specification v0

> Status: Draft baseline (Phase 0)  
> Scope: Core language syntax and semantics for the bootstrap compiler

This document defines the initial core of RUMP. It is intentionally small, explicit, and consistent so the language can be implemented, tested, and understood by both humans and tools.

---

## 1. Design Baseline

RUMP v0 follows these rules:

- Static, strong typing with local type inference.
- Explicit behavior (no implicit conversions, no implicit returns, no null, no exceptions).
- One canonical style enforced by the formatter.
- Deterministic memory management by default (ownership model).
- Native AOT compilation target.
- Small, formal, parse-friendly grammar.

---

## 2. Source Files and Encoding

- Source files use UTF-8.
- File extension: `.rump`.
- Line endings: `\n` (LF) is canonical; `\r\n` is accepted.
- Whitespace is mostly insignificant except where it separates tokens and terminates statements.

Recommended file naming: `snake_case.rump`.

---

## 3. Lexical Structure

### 3.1 Comments

```rump
// line comment

/*
   block comment
*/
```

Block comments do not nest in v0.

### 3.2 Keywords

Reserved keywords in v0:

```text
fn      let     mut     type    enum    trait   impl
mod     use     pub     return  if      else    match
for     while   break   continue
true    false
unsafe  asm     comptime
as      own     ref
```

Reserved for future use:

```text
async   await   where   self    Self    super   crate
const   static  extern  import
```

### 3.3 Identifiers

```ebnf
identifier = (letter | "_") { letter | digit | "_" } ;
letter     = "A"…"Z" | "a"…"z" | "_" ;
digit      = "0"…"9" ;
```

Naming conventions (canonical):

- functions, variables, modules, files: `snake_case`
- types, traits, enums: `PascalCase`
- constants: `SCREAMING_SNAKE_CASE`

### 3.4 Literals

```rump
42          // integer (default i32 when unconstrained)
3.14        // float (default f64 when unconstrained)
"hello"     // string
'h'         // char
true        // bool
false       // bool
```

Integer literals may use underscores for readability: `1_000_000`.

Escape sequences in strings/chars (v0): `\n`, `\r`, `\t`, `\\`, `\"`, `\'`, `\0`.

### 3.5 Operators and Punctuation

```text
+  -  *  /  %
== != < <= > >=
=  += -= *= /= %=
&& || !
&  |  ^  << >>
-> => . , : ::
( ) { } [ ]
?
```

---

## 4. Grammar (v0 EBNF)

This grammar is a readable baseline. The implementation may use an equivalent parser structure.

```ebnf
program        = { module_decl } { use_decl } { item } ;

module_decl    = "mod" path ";"? ;
use_decl       = "use" path ";"? ;

item           = fn_decl
               | type_decl
               | enum_decl
               | trait_decl
               | impl_decl
               | const_decl ;

fn_decl        = [ "pub" ] [ "unsafe" ] "fn" identifier
                 "(" [ params ] ")" [ "->" type ]
                 block ;

params         = param { "," param } [ "," ] ;
param          = identifier ":" type ;

type_decl      = [ "pub" ] "type" identifier [ generic_params ]
                 "{" { field_decl } "}" ;
field_decl     = [ "pub" ] identifier ":" type ;

enum_decl      = [ "pub" ] "enum" identifier [ generic_params ]
                 "{" { enum_variant } "}" ;
enum_variant   = identifier [ "(" [ type_list ] ")" ] [ "," ] ;

trait_decl     = [ "pub" ] "trait" identifier [ generic_params ]
                 "{" { trait_method } "}" ;
trait_method   = "fn" identifier "(" [ params ] ")" [ "->" type ] ;

impl_decl      = "impl" [ generic_params ] type [ "for" type ]
                 "{" { fn_decl } "}" ;

const_decl     = [ "pub" ] "const" identifier ":" type "=" expr ;

generic_params = "[" generic_param { "," generic_param } [ "," ] "]" ;
generic_param  = identifier [ ":" bound_list ] ;
bound_list     = identifier { "+" identifier } ;

type_list      = type { "," type } [ "," ] ;

type           = named_type
               | array_type
               | slice_type
               | tuple_type
               | ptr_type
               | ref_type
               | fn_type ;

named_type     = path [ "[" type_list "]" ] ;
array_type     = "[" type ";" expr "]" ;
slice_type     = "Slice" "[" type "]" ;
tuple_type     = "(" type "," type { "," type } [ "," ] ")" ;
ptr_type       = "*" [ "mut" ] type ;
ref_type       = "ref" [ "mut" ] type ;
fn_type        = "fn" "(" [ type_list ] ")" [ "->" type ] ;

path           = identifier { "." identifier } ;

block          = "{" { stmt } "}" ;

stmt           = let_stmt
               | assign_stmt
               | return_stmt
               | if_stmt
               | while_stmt
               | for_stmt
               | break_stmt
               | continue_stmt
               | match_stmt
               | expr_stmt ;

let_stmt       = "let" [ "mut" ] identifier [ ":" type ] "=" expr ;
assign_stmt    = lvalue assign_op expr ;
assign_op      = "=" | "+=" | "-=" | "*=" | "/=" | "%=" ;
return_stmt    = "return" [ expr ] ;
if_stmt        = "if" expr block [ "else" ( if_stmt | block ) ] ;
while_stmt     = "while" expr block ;
for_stmt       = "for" identifier "in" expr block ;
break_stmt     = "break" ;
continue_stmt  = "continue" ;
match_stmt     = "match" expr "{" { match_arm } "}" ;
match_arm      = pattern "=>" block ;
expr_stmt      = expr ;

pattern        = "_"
               | literal
               | identifier
               | path "(" [ pattern_list ] ")"
               | path "{" [ field_pattern_list ] "}" ;

pattern_list   = pattern { "," pattern } [ "," ] ;
field_pattern_list = field_pattern { "," field_pattern } [ "," ] ;
field_pattern  = identifier [ ":" pattern ] ;

expr           = logic_or ;
logic_or       = logic_and { "||" logic_and } ;
logic_and      = equality { "&&" equality } ;
equality       = compare { ( "==" | "!=" ) compare } ;
compare        = term { ( "<" | "<=" | ">" | ">=" ) term } ;
term           = factor { ( "+" | "-" ) factor } ;
factor         = unary { ( "*" | "/" | "%" ) unary } ;
unary          = ( "!" | "-" | "*" | "&" | "ref" | "mut" "ref" ) unary | postfix ;
postfix        = primary { call | field | index | try_op | as_cast } ;
call           = "(" [ args ] ")" ;
field          = "." identifier ;
index          = "[" expr "]" ;
try_op         = "?" ;
as_cast        = "as" type ;
args           = expr { "," expr } [ "," ] ;

primary        = literal
               | identifier
               | path
               | struct_lit
               | array_lit
               | "(" expr ")"
               | block_expr
               | if_expr ;

struct_lit     = path "{" [ field_inits ] "}" ;
field_inits    = field_init { "," field_init } [ "," ] ;
field_init     = identifier ":" expr ;
array_lit      = "[" [ args ] "]" ;
block_expr     = block ;
if_expr        = if_stmt ;

lvalue         = identifier | postfix ;
literal        = int_lit | float_lit | string_lit | char_lit | "true" | "false" ;
```

### 4.1 Statement Termination

RUMP v0 uses **no semicolons**. Statements end at a line boundary or block boundary. The grammar is newline-sensitive in a strict, limited way:

- A statement continues only when the line clearly cannot end (for example after `(`, `,`, binary operator, or before a closing delimiter).
- The formatter normalizes line breaks to the canonical form.

This keeps source clean while preserving unambiguous parsing.

---

## 5. Types

### 5.1 Primitive Types

| Type | Meaning |
|---|---|
| `i8`, `i16`, `i32`, `i64`, `i128` | Signed integers |
| `u8`, `u16`, `u32`, `u64`, `u128` | Unsigned integers |
| `usize`, `isize` | Pointer-sized integers |
| `f32`, `f64` | Floating point |
| `bool` | Boolean |
| `char` | Unicode scalar value |
| `byte` | Raw byte (`u8` alias in surface syntax) |
| `string` | UTF-8 string (stdlib/core type) |

Default inference:
- integer literal → `i32` when unconstrained
- float literal → `f64` when unconstrained

### 5.2 Composite Types

- Structs: `type Name { ... }`
- Enums (tagged unions): `enum Name { ... }`
- Fixed arrays: `[T; N]`
- Slices: `Slice[T]`
- Tuples: `(T1, T2, ...)`
- Function types: `fn(T1, T2) -> R`

### 5.3 Type Rules

- No implicit numeric conversions.
- Casts are explicit with `as`.
- Generic types are monomorphized at compile time.
- Public API boundaries require explicit types.

---

## 6. Variables and Mutability

```rump
let x = 10
let mut count: i32 = 0
count = count + 1
```

- `let` binds a name.
- Bindings are immutable by default.
- `mut` allows reassignment/mutation through that binding.
- Shadowing is discouraged and may be rejected by the canonical linter in strict mode.

---

## 7. Functions

```rump
fn add(a: i32, b: i32) -> i32 {
    return a + b
}
```

Rules:

- Parameter types are required.
- Return type is required when a value is returned.
- `return` is always explicit.
- No function overloading.

### 7.1 Visibility

- `pub` makes an item public.
- Items are private to the module by default.

---

## 8. Control Flow

### 8.1 If

```rump
if x > 0 {
    io.println("positive")
} else {
    io.println("non-positive")
}
```

Condition must be `bool`.

### 8.2 While

```rump
while i < 10 {
    i = i + 1
}
```

### 8.3 For

```rump
for item in items {
    io.println(item)
}
```

`for` iterates over values provided by a standard iterator protocol (defined in stdlib/core).

### 8.4 Match

```rump
match value {
    Some(x) => {
        io.println(x)
    }
    None => {
        io.println("none")
    }
}
```

- `match` must be exhaustive.
- Patterns are checked by the compiler.

---

## 9. Error Handling

RUMP has no `null` and no exceptions.

### 9.1 Option

```rump
enum Option[T] {
    Some(T)
    None
}
```

### 9.2 Result

```rump
enum Result[T, E] {
    Ok(T)
    Err(E)
}
```

### 9.3 Propagation

`?` propagates an error to the caller:

```rump
fn load(path: string) -> Result[string, IoError] {
    let file = fs.open(path)?
    let data = file.read_all()?
    return Ok(data)
}
```

`?` is the only canonical propagation mechanism in v0.

---

## 10. Memory Model (v0 Baseline)

RUMP uses deterministic memory management by default.

### 10.1 Ownership

- Every value has one owner.
- When the owner goes out of scope, the value is dropped.
- Non-copy values move by default.

```rump
fn main() -> i32 {
    let name = "RUMP"
    let other = name
    return 0
}
```

Copy behavior for plain scalar types (`i32`, `bool`, etc.) is implicit and cheap. Aggregate copy behavior is explicit unless the type is marked as copyable by core rules.

### 10.2 Borrowing

- `ref` creates a read-only borrow.
- `mut ref` creates a mutable borrow.
- A mutable borrow cannot coexist with other borrows to the same value.

```rump
fn len_of(s: ref string) -> usize {
    return s.len()
}
```

The v0 compiler enforces simple borrow rules. Complex lifetime-heavy patterns should use owned values, handles, or arenas.

### 10.3 Arenas and Regions

RUMP provides arena/region allocation in the standard library for batch lifetimes. Arenas allow fast allocation and bulk deallocation.

### 10.4 Unsafe

Unsafe operations are explicit:

```rump
@unsafe
fn read_ptr(p: *u8) -> u8 {
    return *p
}
```

Unsafe is required for raw pointer dereference, FFI calls, inline assembly, and other low-level operations.

---

## 11. Modules and Packages

### 11.1 Modules

- `mod` declares the module path.
- `use` imports symbols/paths.
- One file represents one module.

```rump
mod math.vec

use std.io
```

### 11.2 Packages

A package is defined by `rump.toml`:

```toml
[package]
name = "hello"
version = "0.1.0"
edition = "2026"

[target]
kind = "bin"
```

---

## 12. Interop

RUMP treats C interop as a core feature.

```rump
extern "C" fn puts(msg: *u8) -> i32
```

Planned low-level features (phased rollout):

- `@repr(C)` for C-compatible layouts
- raw pointers
- inline `asm` blocks
- freestanding mode (no std)

---

## 13. Canonical Style

The formatter is the source of truth for layout.

Baseline style rules:

- 4 spaces indentation
- one statement per line
- opening brace on the same line
- no semicolons
- explicit `return`
- grouped imports (`mod`, std, external, local)

Canonical formatting is required to keep code easy to read, diff, and analyze.
