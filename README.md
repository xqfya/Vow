<img src="assets/vow.svg" width="96" alt="Vow logo">

# Vow

A small, native, memory-safe language with no garbage collector and no lifetime
annotations. Functions promise what they do, and the compiler holds them to it.

The compiler is written in Vow, in `compiler/`, and compiles itself. A second
one in `src/`, written in Rust with no dependencies, exists to build the first
from nothing. Both generate C, which GCC or Clang optimises. The one in Vow can
also generate LLVM IR.

```
vow greet(name: String) uses Console {
    print("Hello, {name}")
}

vow main() uses Console {
    greet("world")
}
```

**New to Vow? Start with [docs/guide.md](docs/guide.md).** There is also a
[reference](docs/reference.md), a [list of the library](docs/library.md), and
[what stays the same](docs/stability.md) between versions.

## Use it

Needs Rust to build the compiler, and GCC or Clang to compile Vow programs
(set `VOW_CC` to pick one). `build.bat` or `sh build.sh` does the first two steps:

```
cargo build --release                                        # the Rust one
target/release/vow build compiler/main.vow -o vow.exe        # the Vow one
./vow run examples/tour.vow
./vow build compiler/main.vow -o vow2.exe                    # Vow builds Vow
```

`examples/tour.vow` shows most of the language in one file.

## The words

| Vow | Means |
|---|---|
| `vow` | a function, and the type of one |
| `record`, `choice` | a group of fields, one of several variants |
| `when` | pattern matching |
| `edit`, `take` | may change an argument, takes it for good |
| `expects`, `promises` | what must be true before and after a call |
| `pact`, `keeps` | functions a type must have, and a type having them |

## Packages and debugging

```
vow new game                                  # a project
vow add github.com/ann/shapes@v1.0            # a package, from its Git repository
vow debug main.vow                            # step through it with GDB
```

Packages are pinned to exact commits in `vow-lock.json`, run nothing when
installed, and cannot use files outside their folder. `vow add` says which effects a
package has. There is no central list of packages: an address is all it takes.

## Encrypted programs

```
vow --encrypt build game.vow -o game.exe
```

This asks for a password and builds one file that holds the program encrypted.
Running it asks for the password, then runs the program as usual, with its
arguments, input and exit code. A wrong password or a changed file stops it. Set
`VAULT64_PASSWORD` to skip the question, for example in a script.

- Nobody can recover a lost password. Keep the source.
- While it runs, the program is an ordinary file in the temporary folder, removed
  when it ends. So this keeps out people without the password, but someone who has
  it can copy the program. A crash or power cut can leave the file behind.
- The strength is that of the password. The file can be guessed at offline, and
  scrypt only makes each guess slow and use 128 MB.
- Antivirus programs can be suspicious of programs that unpack another one.

The encryption is `lib/vault64.vow`, a port of the Rust tool vault64: 8 to 16
homemade layers in random order, for fun, inside AES-256-GCM, which does the
protecting. `tools/vault64.vow` encrypts text and swaps messages with the original.

## Editor and Windows

```
python editors/install.py                                    # every editor below
powershell -ExecutionPolicy Bypass -File windows/install.ps1 # .vow icon, "Run with Vow"
```

It covers VS Code, Cursor, Kiro, Windsurf, VSCodium, Antigravity, Trae, Positron
and Void, whichever are installed; `--remove` takes it out again. For others based
on VS Code, choose "Install from VSIX..." and pick `editors/vscode/vow.vsix`.

The extension adds completion, errors as you type, go to definition, hover,
references, an outline, highlighting, snippets, and buttons to run and debug.
Debugging needs GDB 14 or newer. Other editors can use `vow lsp`; see
[docs/reference.md](docs/reference.md#editors).
The Windows script changes the current user only, and `-Uninstall` undoes it.
`py assets/make.py` redraws the logo and `python editors/vscode/package.py`
repacks the extension.

## What it promises

| Promise | How |
|---|---|
| No use after free, double free or dangling pointer | one owner per value, checked when compiling |
| No null | `Option<T>` |
| No ignored failure | `Result<T, E>`, `?`, and an error if you drop one |
| No hidden side effects | `uses Console, File, Clock, Env, Process, Thread, Network, Window, Foreign` in the signature |
| No out-of-bounds access or silent overflow | checked at run time; `+%` and `as%` wrap on purpose |
| No data races | a thread owns what it is given; parallel loops only change their own item |
| No forgotten case | `when` must be exhaustive |
| Stated assumptions | `expects` and `promises`, checked at run time |

Everything outside `unsafe { ... }` keeps these promises, as long as the unsafe
code and the C it calls do what they say.

## Memory in one minute

A parameter is borrowed (read-only) by default. `edit` may change it, and the
caller writes `edit` too. `take` takes it for good.

```
vow total(xs: List<Int>) -> Int        // looks
vow add(xs: edit List<Int>, x: Int)     // changes: add(edit xs, 1)
vow send(xs: take List<Int>)            // takes: xs is gone afterwards
```

References exist only as parameters, loop variables and match bindings. They
cannot be stored or returned, which is why no lifetimes are needed. The price is
that you sometimes return an index, or `.clone()`, where Rust would return a
reference.

## Pacts

```
pact Shape {
    vow area(shape: Self) -> Float
    vow describe(shape: Self) -> String { "area {shape.area()}" }    // a default
}

Circle keeps Shape {
    vow area(shape: Self) -> Float { 3.14 * shape.radius * shape.radius }
}

List<T: Shape> keeps Shape { ... }              // for every list of shapes

vow total<T: Shape + Ordered>(xs: List<T>) -> Float { ... }
```

A generic function is checked as written, so it can only use what its pacts
allow. `Ordered` (`compare`) gives a type `<`, `<=`, `>`, `>=`, `max` and `sort`.

## Closures

```
xs.map(|x| x * 2)                        // a function made on the spot
xs.map(double)                           // or one that has a name
xs.each(edit |x| total += x)             // `edit`: changes variables around it
vow adder(n: Int) -> vow(Int) -> Int { |x| x + n }
let say = |s: String| print(s)           // its type is `vow(String) uses Console`
```

A closure passed to a function that only borrows it looks at the variables around
it. One that is stored, returned or given to a thread owns what it uses, so
those variables move into it. A function type lists its effects too, so nothing
can hide behind one. `examples/pacts.vow` shows both.

## Threads

```
let task = spawn work(data)              // `data` now belongs to the thread
let answer = task.wait()                 // dropping a task also waits for it

for x in parallel edit xs { x *= 2 }      // split across the cores
for i, x in parallel edit xs { x = i }    // with the index
for i in parallel 0..n { ... }           // over a range

let jobs: Channel<Job> = channel(16)     // holds up to 16 values
jobs.send(job)                           // waits while full
jobs.receive()                           // `None` once closed and empty
jobs.clone()                             // another handle, for another thread
```

Inside a parallel loop everything declared outside it is read-only, so there is
nothing to race on. `break`, `return` and `?` cannot leave one. All of this needs
`uses Thread`. `VOW_THREADS` sets how many threads loops use. See
`examples/threads.vow`.

## Calling C

```
import "std:ffi"

extern "user32" vow beep(kind: U32) -> I32 = "MessageBeep"   // a library, and C's name
extern vow printf(format: Ptr<U8>, ...) -> I32               // any number of arguments
extern record Point { x: I32, y: F32 }                       // laid out as C would
extern record File                                           // only C knows what is inside

unsafe { beep(0) }                                           // needs `uses Foreign`
```

| Type | Means |
|---|---|
| `Ptr<T>`, `MutPtr<T>` | a C pointer that may read, or also write; may be null |
| `extern vow(A, B) -> R` | a C function pointer; a Vow function with a name can be one |
| `Handle<T>` | a pointer that closes itself when its last copy goes |
| `Array<T, 8>` | eight values in place, as in a C structure |
| `F32` | a single-precision number |

Making and comparing pointers is safe. These need `unsafe`: following a pointer,
moving it with `offset`, converting it to another type, and calling C. What can
be checked still is: a null pointer, a badly aligned conversion or an index
outside an `Array` stops the program, and C can only be given types it has.

A plain pointer does not keep anything alive, so in `unsafe` code it is up to you
that what it points to still exists. Where possible, use a `Handle`, which cannot
be used after it is closed or closed twice:

```
let file = unsafe { own(open_it(), close_it) }   // runs `close_it` once, at the end
let memory: Handle<F32> = buffer(1024)           // zeroed, given back by itself
```

Shared libraries load while the program runs:

```
let lib = open_library("sqlite3.dll")?           // an error says why it failed
let version: Symbol<extern vow() -> I32> =
    unsafe { lib.symbol("sqlite3_libversion_number")? }
print("{unsafe { (version.call)() }}")
```

A library stays loaded while anything found in it is in use. `unload` lets go of
it early, and says whether it was the last user. The type of a symbol is
your word: nothing can check it. A name without a folder is looked for beside
the program and in Windows itself, never in the current folder. On Linux it is
looked for where the system does.
`examples/native.vow` shows calls in both directions.

## LLVM

```
vow --llvm build game.vow                                     # instead of C
vow --llvm --cpu native --fast-math run examples/neural.vow   # as fast as it gets
vow emit-llvm game.vow                                        # shows the IR
```

This writes LLVM IR straight from the checked program (`compiler/llvm.vow`), and
gives it to LLVM's `opt` and `llc`. Get those with `rustup component add
llvm-tools`, or set `VOW_LLVM` to their folder. GCC or Clang is still needed, for
the runtime and for linking.

- `--cpu native` uses all this processor has, such as AVX2, so the program may not
  start on an older one. The default runs on any 64-bit PC.
- `--fast-math` lets sums of floats be reordered. Results can differ in the last
  digits, and that is what allows a dot product to be vectorised.
- `--target` writes for another system: `x86_64-unknown-linux-gnu` or
  `aarch64-unknown-linux-gnu`. Set `VOW_CC` to its C compiler. Programs for Linux on
  x86-64 are tested, those for ARM are not.
- Only the compiler in Vow has this. The Rust one just has to build that one.

## Libraries

Programs import these with `import "std:name"`. [docs/library.md](docs/library.md)
lists them. `files` has folders, `system` HTTPS and starting programs, `window` one
window drawn by the program (Windows only), `ffi` helps with C, and `secret` has
random bytes and hidden input. `json`, `zip`, `sha1`, `crypto` (SHA-256, scrypt,
SHAKE256, AES-256-GCM), `unicode` (NFC) and `vault64` are plain Vow. The crypto passes
the published test vectors, but has not been audited and is not hardened against
timing attacks.

A big example is Vow Launcher, a Minecraft launcher.

## Limits today

- No async.
- A list holds one type, so there is no list of different types keeping a pact;
  use a `choice`. Functions in a pact have no type parameters of their own, and
  one pact cannot require another.
- A closure that is kept cannot change what it owns, and cannot be cloned.
- Contracts are checked when running, not proven.
- `import` puts everything in one namespace.
- C unions, bit fields and packed records have no equivalent yet, and closures
  cannot be passed to C.
- No GPU code, and no vector types: loops are vectorised by the C compiler or LLVM.
- No debugging with `--llvm`, or on a Mac.
- Windows, and keeping secrets with `protect_into`, only work on Windows.
- Freeing a very long linked list recurses, and can overflow the stack.
- Safety checks stop some loops being vectorised. Pointers in `unsafe` code avoid
  them (see `bench/tensor.vow`).
- Threads can still deadlock, for example by waiting on a channel nobody closes.
- A parallel loop runs on a limited number of threads, so its rounds must not
  wait for each other. Use `spawn` for that.
- `spawn` makes a real system thread each time; there is no pool.
- Tested on Windows and Linux with GCC. Mac support is written but has never been run.

## Licence

MIT (see `LICENSE`). `lib/nfc.txt` is Unicode data, under `lib/nfc.LICENSE`.

## Speed

`python bench/run.py` compares equivalent programs. `python bench/run.py 1` is a
quick pass. `Rust+ovf` has overflow checks on, as Vow always does. C uses `-O2`,
the same as Vow.

`python bench/llvm.py ./vow.exe` compares both backends with C. In seconds, on an
Intel Core i5-12400F:

| | Vow, C | Vow, LLVM | Vow, LLVM tuned | C `-O2` | C tuned |
|---|---|---|---|---|---|
| `tensor` | 0.689 | 0.308 | 0.099 | 0.318 | 0.105 |
| `matmul` | 0.663 | 0.301 | 0.187 | 0.306 | 0.164 |
| `nbody` | 0.323 | 0.297 | 0.230 | 0.334 | 0.260 |
| `sieve` | 0.636 | 0.657 | 0.638 | 0.578 | 0.567 |
| `trees` | 0.488 | 0.449 | 0.459 | 0.422 | 0.427 |
Tuned is `--cpu native --fast-math` for Vow, and `-O3 -march=native -ffast-math`
for C. `tensor` uses pointers, the others are ordinary safe code.

`python bench/parallel.py` measures parallel loops against C with OpenMP.

## Tests

`cargo test --release` runs programs that must work (also checked for leaks and
invalid frees), programs that must be rejected, and programs that must stop with
a clear message. `VOW_BLESS=1` rewrites the expected output, so review the diff.

`python tests/selfhost.py` proves the two compilers agree byte for byte on every
program here, and that the Vow one rebuilds itself unchanged. Run it after any
change to a compiler, and make the change in both. It also runs everything through
LLVM, if that is installed.

`python tests/tools.py` tests editor help, packages and debugging, and `python
tests/docs.py` runs every program in `docs/`. On GitHub, `.github/workflows/test.yml`
runs all of it on Windows, Linux and Mac.

To test only LLVM: `VOW_EXE=./vow.exe VOW_FLAGS=--llvm
cargo test --release`.

## How it is built

`lexer` -> `parser` -> `check` (types, effects, generics) -> `borrow`
(ownership) -> `codegen` (C) or `llvm` (LLVM IR). Both compilers have the same passes under the same
names. They share the library, `lib/prelude.vow` (mostly in Vow), the C bodies of
builtins, `lib/builtins.txt`, and the C runtime, `src/runtime.h`. Programs that use
the network, other processes or a window also get `src/system.h`, and programs that
use `lib/secret.vow` get `src/secret.h`; `src/native.h` loads libraries. With
`--llvm`, the runtime and the less common builtins are still that C, reached through
`src/llvm.h`. `--encrypt` also builds `lib/locked.vow`,
which is part of the compiler and becomes the start of the encrypted program.

Only the compiler in Vow has the tools: `front` (files to checked functions) serves
both `main` and `server` (`vow lsp`), and `packages` is the package manager.
