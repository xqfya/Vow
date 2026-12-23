# Vow in brief

For people who can program already. [guide.md](guide.md) explains things from the
start, and [library.md](library.md) lists the functions that come with Vow.

## Files

`.vow` files are UTF-8. A statement ends at the end of the line, unless the line
clearly goes on. Comments start with `//`; `///` documents what follows.

```
import "file.vow"      // relative to this file
import "std:json"      // the standard library
import "pkg:shapes"    // packages/shapes/shapes.vow; "pkg:shapes/x" for another file
const LIMIT: Int = 10
```

Imports share one namespace, and each file is loaded once. `embed("file")` is the
contents of a file as a string constant. Order of declaration does not matter.

## Types

| Type | Holds |
|---|---|
| `Int`, `I8` `I16` `I32`, `U8` `U16` `U32` `U64` | whole numbers; `Int` has 64 bits, and `I64` is the same type |
| `Float`, `F32` | double and single precision |
| `Bool`, `Unit` | `true` or `false`; nothing |
| `String` | bytes, usually UTF-8; `s[i]` is a `U8` |
| `List<T>`, `Array<T, 8>`, `Map<K, V>` | many; exactly eight, in place; by key |
| `Option<T>`, `Result<T, E>` | `Some(x)` or `None`; `Ok(x)` or `Err(e)` |
| `Box<T>` | one value on the heap, for types that contain themselves |
| `Task<T>`, `Channel<T>` | a running thread; a queue between threads |
| `vow(A, edit B) -> C uses Console` | a function |
| `Never` | the result of what does not return, such as `panic` |
| `Ptr<T>`, `MutPtr<T>`, `Handle<T>`, `extern vow(A) -> B` | for C; see the README |

Literals: `1_000`, `0xFF`, `0b101`, `1.5`, `'a'` (a `U8`), `"text {value}"`,
`[1, 2]`. Escapes: `\n \t \r \0 \\ \" \' \{ \}`.

## Declarations

```vow
record Pair<A, B> { first: A, second: B }
choice Tree<T> {
    Leaf
    Node(Box<Tree<T>>, T, Box<Tree<T>>)
}
pact Named { vow name(it: Self) -> String }
Pair<A, B> keeps Named { vow name(it: Self) -> String { "pair" } }

vow largest<T: Ordered>(xs: List<T>) -> Option<T>
    expects xs.len() < 1000
    promises is_some(result) == (xs.len() > 0)
{
    if xs.len() == 0 { return None }
    var best = xs[0].clone()
    for x in xs { if x > best { best = x.clone() } }
    Some(best)
}
```

Functions may share a name if their first parameters have different types.
`x.f(y)` is `f(x, y)`. If `f` is a field that holds a function, write `(x.f)(y)`.

## Expressions

From loosest to tightest:

| Operators | |
|---|---|
| <code>&#124;&#124;</code>, then `&&` | stop as soon as the answer is known |
| `==` `!=` `<` `<=` `>` `>=` | the last four need `Ordered` |
| <code>&#124;</code>, `^`, `&`, `<<` `>>` | on bits |
| `+` `-` `+%` `-%` | `%` after an operator wraps around |
| `*` `/` `%` `*%` | |
| `as`, `as%` | convert, stopping if it does not fit; or keep the low bits |
| `-x` `!x` `*box` | |
| `f(x)` `x.y` `x[i]` `x?` | |

`if`, `when` and blocks have a value. `x?` gives back `None` or `Err` from the
current function. Whole numbers never overflow silently.

## Statements

```
let x = 1                          var y: Int = 2
y += 1                             xs[0] = 5
for x in xs { }                    for i, x in xs { }
for x in edit xs { x += 1 }        for i in 0..10 { }
while y < 5 { break }              for x in parallel edit xs { }
when shape { Circle(r) => r, _ => 0.0 }
when edit place { Some(x) => x += 1, None => {} }
when take value { Some(x) => keep(x), None => {} }
unsafe { call_into_c() }
```

## Ownership

| Parameter | Call | Meaning |
|---|---|---|
| `x: T` | `f(x)` | borrowed: read only |
| `x: edit T` | `f(edit x)` | borrowed: may change, and nobody else sees it meanwhile |
| `x: take T` | `f(x)` | moved: gone for the caller |

Numbers, `Bool` and records of only those are copied instead of moved. Borrowed
values cannot be stored or returned. `replace(edit place, new)` takes a value out of
something you only borrow.

## Effects

`uses` lists what a function does to the outside: `Console`, `File`, `Clock`, `Env`,
`Process`, `Thread`, `Network`, `Window`, `Foreign`. A caller needs every effect of
what it calls. Closures and function types have effects too.

## Commands

```
vow run FILE [args]           vow new NAME
vow build FILE [-o OUT]       vow add ADDRESS[@VERSION] [NAME]
vow check FILE                vow remove NAME
vow debug FILE [args]         vow install
vow emit-c FILE               vow update [NAME]
vow emit-llvm FILE            vow lsp
```

Options go before the file: `--debug`, `--track-memory`, `--window`, `--encrypt`,
`--llvm`, `--cpu`, `--fast-math`, `--target`. `vow` on its own explains them.

Settings: `VOW_CC` (the C compiler), `VOW_LLVM` (folder of `opt` and `llc`),
`VOW_GDB` (the debugger), `VOW_THREADS` (threads for parallel loops).

## Packages

`vow.json`, which you may edit:

```json
{
  "name": "game",
  "packages": {
    "shapes": { "from": "https://github.com/ann/shapes", "version": "v1.2" }
  }
}
```

`from` is an `https` or `ssh` address, or a folder on this computer. `version` is a
tag, a branch or a commit; without one it is the newest when added. The commits
really used are in `vow-lock.json`, and only `vow add` and `vow update` change them.

Packages can need packages. All of them end up in `packages/`, once each. If two ask
for different versions of a third, your own project decides by adding it.

Installing never runs anything from a package, and a package cannot import or embed
files outside its folder. Once you call it, it can do whatever its effects say.

## Editors

`vow lsp` speaks the Language Server Protocol on standard input and output:
completion, errors, hover, definition, references, highlights, outline and
argument help. In Neovim, for example:

```lua
vim.filetype.add({ extension = { vow = "vow" } })
vim.api.nvim_create_autocmd("FileType", { pattern = "vow", callback = function()
  vim.lsp.start({ name = "vow", cmd = { "vow", "lsp" } })
end })
```
