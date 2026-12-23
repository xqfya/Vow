<img src="assets/vow.svg" width="96" alt="Vow logo">

# Vow

A small, native, memory-safe language with no garbage collector and no lifetime
annotations. Functions promise what they do, and the compiler holds them to it.

The compiler is written in Vow, in `compiler/`, and compiles itself. A second
one in `src/`, written in Rust with no dependencies, exists to build the first
from nothing. Both generate C, which GCC or Clang optimises.

```
vow greet(name: String) uses Console {
    print("Hello, {name}")
}

vow main() uses Console {
    greet("world")
}
```

## Use it

Needs Rust to build the compiler, and GCC or Clang to compile Vow programs
(set `VOW_CC` to pick one).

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

## Editor and Windows

```
python editors/install.py                                    # every editor below
powershell -ExecutionPolicy Bypass -File windows/install.ps1 # .vow icon, "Run with Vow"
```

It covers VS Code, Cursor, Kiro, Windsurf, VSCodium, Antigravity, Trae, Positron
and Void, whichever are installed; `--remove` takes it out again. For others based
on VS Code, choose "Install from VSIX..." and pick `editors/vscode/vow.vsix`.

The extension adds highlighting, snippets, a Run button, and errors as you save.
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

`extern vow` calls C, so code marked `uses Foreign` is only as safe as that C.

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

## Libraries

Programs import these from `lib/` when they need them. `system.vow` (HTTPS,
folders, secrets, starting programs) and `window.vow` (one window, drawn by the
program) work on Windows only. `json.vow`, `zip.vow` and `sha1.vow` are plain Vow
and work anywhere. `python tests/selfhost.py` proves that the two compilers agree
and that Vow rebuilds itself.

A big example is Vow Launcher, a Minecraft launcher.

## Limits today


- No async or package manager.
- A list holds one type, so there is no list of different types keeping a pact;
  use a `choice`. Functions in a pact have no type parameters of their own, and
  one pact cannot require another.
- A closure that is kept cannot change what it owns, and cannot be cloned.
- Contracts are checked when running, not proven.
- `import` puts everything in one namespace.
- `extern vow` handles numbers and booleans only; there are no raw pointers.
- Freeing a very long linked list recurses, and can overflow the stack.
- Safety checks stop the C compiler vectorising some loops (see `matmul`).
- Threads can still deadlock, for example by waiting on a channel nobody closes.
- A parallel loop runs on a limited number of threads, so its rounds must not
  wait for each other. Use `spawn` for that.
- `spawn` makes a real system thread each time; there is no pool.
- Tested on Windows with GCC only.

## Licence

MIT (see `LICENSE`).

## Speed

`python bench/run.py` compares equivalent programs. `python bench/run.py 1` is a
quick pass. `Rust+ovf` has overflow checks on, as Vow always does. C uses `-O2`,
the same as Vow.

`python bench/parallel.py` measures parallel loops against C with OpenMP.

## Tests

`cargo test --release` runs programs that must work (also checked for leaks and
invalid frees), programs that must be rejected, and programs that must stop with
a clear message. `VOW_BLESS=1` rewrites the expected output, so review the diff.

`python tests/selfhost.py` proves the two compilers agree byte for byte on every
program here, and that the Vow one rebuilds itself unchanged. Run it after any
change to a compiler, and make the change in both.

## How it is built

`lexer` -> `parser` -> `check` (types, effects, generics) -> `borrow`
(ownership) -> `codegen` (C). Both compilers have the same passes under the same
names. They share the library, `lib/prelude.vow` (mostly in Vow), the C bodies of
builtins, `lib/builtins.txt`, and the C runtime, `src/runtime.h`. Programs that use
the network, other processes or a window also get `src/system.h`.
