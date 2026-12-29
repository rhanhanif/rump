# Spesifikasi Inti RUMP v0

> Status: Draft baseline (Fase 0)  
> Cakupan: Sintaks dan semantik inti bahasa untuk bootstrap compiler

Dokumen ini mendefinisikan inti awal RUMP. Desainnya sengaja dibuat kecil, eksplisit, dan konsisten agar bahasa ini mudah diimplementasikan, diuji, dan dipahami oleh manusia maupun tooling.

---

## 1. Baseline Desain

RUMP v0 mengikuti aturan berikut:

- Tipe statis dan kuat dengan inferensi tipe lokal.
- Perilaku eksplisit (tanpa konversi implisit, tanpa return implisit, tanpa null, tanpa exception).
- Satu gaya kanonik yang ditegakkan formatter.
- Manajemen memori deterministik secara default (model ownership).
- Target kompilasi AOT native.
- Grammar kecil, formal, dan mudah diparse.

---

## 2. File Sumber dan Encoding

- File sumber menggunakan UTF-8.
- Ekstensi file: `.rump`.
- Line ending: `\n` (LF) adalah bentuk kanonik; `\r\n` diterima.
- Whitespace umumnya tidak signifikan kecuali sebagai pemisah token dan terminator statement.

Penamaan file yang direkomendasikan: `snake_case.rump`.

---

## 3. Struktur Leksikal

### 3.1 Komentar

```rump
// komentar satu baris

/*
   komentar blok
*/
```

Komentar blok tidak bersarang di v0.

### 3.2 Keyword

Keyword yang dicadangkan di v0:

```text
fn      let     mut     type    enum    trait   impl
mod     use     pub     return  if      else    match
for     while   break   continue
true    false
unsafe  asm     comptime
as      own     ref
```

Dicadangkan untuk penggunaan masa depan:

```text
async   await   where   self    Self    super   crate
const   static  extern  import
```

### 3.3 Identifier

```ebnf
identifier = (letter | "_") { letter | digit | "_" } ;
letter     = "A"…"Z" | "a"…"z" | "_" ;
digit      = "0"…"9" ;
```

Konvensi penamaan (kanonik):

- fungsi, variabel, modul, file: `snake_case`
- type, trait, enum: `PascalCase`
- konstanta: `SCREAMING_SNAKE_CASE`

### 3.4 Literal

```rump
42          // integer (default i32 jika tidak dibatasi konteks)
3.14        // float (default f64 jika tidak dibatasi konteks)
"hello"     // string
'h'         // char
true        // bool
false       // bool
```

Literal integer boleh memakai underscore untuk keterbacaan: `1_000_000`.

Escape sequence pada string/char (v0): `\n`, `\r`, `\t`, `\\`, `\"`, `\'`, `\0`.

### 3.5 Operator dan Tanda Baca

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

## 4. Grammar (EBNF v0)

Grammar ini adalah baseline yang mudah dibaca. Implementasi parser boleh memakai struktur setara.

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

### 4.1 Terminasi Statement

RUMP v0 **tidak memakai semicolon**. Statement berakhir pada batas baris atau batas block. Grammar bersifat newline-sensitive secara ketat dan terbatas:

- Statement lanjut ke baris berikutnya hanya jika baris sebelumnya jelas belum selesai (misalnya setelah `(`, `,`, operator biner, atau sebelum delimiter penutup).
- Formatter menormalkan pemenggalan baris ke bentuk kanonik.

Pendekatan ini menjaga kode tetap bersih tetapi masih mudah diparse secara deterministik.

---

## 5. Tipe

### 5.1 Tipe Primitif

| Tipe | Arti |
|---|---|
| `i8`, `i16`, `i32`, `i64`, `i128` | Integer bertanda |
| `u8`, `u16`, `u32`, `u64`, `u128` | Integer tak bertanda |
| `usize`, `isize` | Integer seukuran pointer |
| `f32`, `f64` | Floating point |
| `bool` | Boolean |
| `char` | Nilai scalar Unicode |
| `byte` | Byte mentah (alias `u8` di surface syntax) |
| `string` | String UTF-8 (tipe core/stdlib) |

Inferensi default:
- literal integer → `i32` jika tidak dibatasi konteks
- literal float → `f64` jika tidak dibatasi konteks

### 5.2 Tipe Komposit

- Struct: `type Name { ... }`
- Enum (tagged union): `enum Name { ... }`
- Array tetap: `[T; N]`
- Slice: `Slice[T]`
- Tuple: `(T1, T2, ...)`
- Tipe fungsi: `fn(T1, T2) -> R`

### 5.3 Aturan Tipe

- Tidak ada konversi numerik implisit.
- Cast harus eksplisit dengan `as`.
- Tipe generic di-monomorphize saat compile-time.
- Boundary API publik wajib punya tipe eksplisit.

---

## 6. Variabel dan Mutabilitas

```rump
let x = 10
let mut count: i32 = 0
count = count + 1
```

- `let` membuat binding nama.
- Binding bersifat immutable secara default.
- `mut` mengizinkan reassignment/mutasi melalui binding tersebut.
- Shadowing tidak dianjurkan dan dapat ditolak oleh linter kanonik pada mode ketat.

---

## 7. Fungsi

```rump
fn add(a: i32, b: i32) -> i32 {
    return a + b
}
```

Aturan:

- Tipe parameter wajib.
- Tipe return wajib jika fungsi mengembalikan nilai.
- `return` selalu eksplisit.
- Tidak ada function overloading.

### 7.1 Visibilitas

- `pub` membuat item menjadi publik.
- Item bersifat privat terhadap modul secara default.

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

Kondisi harus bertipe `bool`.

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

`for` melakukan iterasi pada nilai yang mengikuti protokol iterator standar (didefinisikan di stdlib/core).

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

- `match` harus exhaustive.
- Pattern diperiksa oleh compiler.

---

## 9. Error Handling

RUMP tidak memiliki `null` dan tidak memiliki exception.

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

### 9.3 Propagasi

`?` mempropagasi error ke pemanggil:

```rump
fn load(path: string) -> Result[string, IoError] {
    let file = fs.open(path)?
    let data = file.read_all()?
    return Ok(data)
}
```

`?` adalah satu-satunya mekanisme propagasi kanonik di v0.

---

## 10. Model Memori (Baseline v0)

RUMP memakai manajemen memori deterministik secara default.

### 10.1 Ownership

- Setiap nilai punya satu owner.
- Saat owner keluar scope, nilai akan di-drop.
- Nilai non-copy di-move secara default.

```rump
fn main() -> i32 {
    let name = "RUMP"
    let other = name
    return 0
}
```

Perilaku copy untuk tipe scalar sederhana (`i32`, `bool`, dll.) bersifat implisit dan murah. Perilaku copy untuk aggregate harus eksplisit kecuali tipe tersebut dinyatakan copyable oleh aturan core.

### 10.2 Borrowing

- `ref` membuat borrow read-only.
- `mut ref` membuat borrow mutable.
- Borrow mutable tidak boleh hidup bersamaan dengan borrow lain ke nilai yang sama.

```rump
fn len_of(s: ref string) -> usize {
    return s.len()
}
```

Compiler v0 menegakkan aturan borrow sederhana. Pola kompleks yang berat di sisi lifetime sebaiknya memakai owned value, handle, atau arena.

### 10.3 Arena dan Region

RUMP menyediakan alokasi arena/region di standard library untuk lifetime batch. Arena memungkinkan alokasi cepat dan dealokasi sekaligus.

### 10.4 Unsafe

Operasi unsafe harus eksplisit:

```rump
@unsafe
fn read_ptr(p: *u8) -> u8 {
    return *p
}
```

`unsafe` diperlukan untuk dereference raw pointer, pemanggilan FFI, inline assembly, dan operasi low-level lainnya.

---

## 11. Modul dan Package

### 11.1 Modul

- `mod` mendeklarasikan path modul.
- `use` mengimpor simbol/path.
- Satu file merepresentasikan satu modul.

```rump
mod math.vec

use std.io
```

### 11.2 Package

Package didefinisikan oleh `rump.toml`:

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

RUMP memperlakukan interop C sebagai fitur inti.

```rump
extern "C" fn puts(msg: *u8) -> i32
```

Fitur low-level yang direncanakan (rollout bertahap):

- `@repr(C)` untuk layout kompatibel C
- raw pointer
- blok `asm` inline
- mode freestanding (tanpa std)

---

## 13. Gaya Kode Kanonik

Formatter adalah sumber kebenaran untuk layout.

Aturan gaya baseline:

- indentasi 4 spasi
- satu statement per baris
- kurung kurawal buka di baris yang sama
- tanpa semicolon
- `return` eksplisit
- import dikelompokkan (`mod`, std, eksternal, lokal)

Formatting kanonik dipakai agar kode mudah dibaca, di-diff, dan dianalisis.
