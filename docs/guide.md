# Learn Vow

This guide takes you from nothing to a small, useful program. You don't need to
know another language, though it helps to have seen some code before.

Every program here is complete: copy it into a file, run it, and change it to see
what happens. The text under each one is what it prints.

1. [Set up](#set-up)
2. [Your first program](#your-first-program)
3. [Values and names](#values-and-names)
4. [Decisions and loops](#decisions-and-loops)
5. [Functions](#functions)
6. [Promises about effects](#promises-about-effects)
7. [Lists and maps](#lists-and-maps)
8. [Records](#records)
9. [Choices and `when`](#choices-and-when)
10. [When there is no answer](#when-there-is-no-answer)
11. [When something fails](#when-something-fails)
12. [Who owns a value](#who-owns-a-value)
13. [Functions as values](#functions-as-values)
14. [Pacts](#pacts)
15. [A real program: a to-do list](#a-real-program-a-to-do-list)
16. [Threads](#threads)
17. [Several files, the library and packages](#several-files-the-library-and-packages)
18. [Finding mistakes](#finding-mistakes)

## Set up

You need three things:

- **Rust**, from <https://rustup.rs>, to build the compiler the first time.
- **GCC or Clang**. On Windows, install [MSYS2](https://www.msys2.org), open its
  terminal and run `pacman -S mingw-w64-x86_64-gcc mingw-w64-x86_64-gdb`. On
  Linux, install `gcc` and `gdb` with your package manager. On a Mac, run
  `xcode-select --install`.
- **This folder**. On Windows double-click `build.bat`; on Linux and Mac run
  `sh build.sh`.

That makes `vow.exe` (or `vow`). To use it from any folder on Windows, search the
Start menu for "environment variables", edit `Path`, and add this folder.

For your editor, run `python editors/install.py`. It adds Vow to VS Code, Cursor
and the editors related to them. You then get suggestions, errors while you type,
and buttons to run and debug a file.

## Your first program

Start a project:

```
vow new hello
cd hello
vow run main.vow
```

`main.vow` holds this:

```vow
vow main() uses Console {
    print("Hello from hello!")
}
```
```text
Hello from hello!
```

Every program starts at `main`. `vow` begins a function, because a function in Vow
makes promises, and `uses Console` is one of them: this function writes to the
screen. More on that [below](#promises-about-effects).

`vow build main.vow` makes a program you can give to someone else.

## Values and names

```vow
vow main() uses Console {
    let name = "Ada"
    var score = 10
    score += 5
    let half = score as Float / 2.0
    print("{name} has {score} points, half is {half}")
    print("{name.len()} letters, {score > 12}")
}
```
```text
Ada has 15 points, half is 7.5
3 letters, true
```

- `let` names a value that stays the same. `var` names one that can change. Use
  `let` unless you need `var`.
- `{ }` inside text puts a value there. For a real bracket, write `\{`.
- The usual types are `Int` (whole numbers), `Float` (with a decimal point),
  `Bool` (`true` or `false`) and `String` (text). Vow works them out by itself.
- Numbers never turn into another type on their own. `as` converts them.
- A whole number that gets too big stops the program with a message, rather than
  carrying on with a wrong value.

`//` starts a comment.

## Decisions and loops

```vow
vow main() uses Console {
    for n in 1..6 {
        if n % 2 == 0 {
            print("{n} is even")
        } else if n == 5 {
            print("{n} is the last")
        } else {
            print("{n} is odd")
        }
    }

    var left = 3
    while left > 0 {
        left -= 1
        if left == 1 { continue }
        print("{left} left")
    }

    let size = if left == 0 { "empty" } else { "full" }
    print(size)
}
```
```text
1 is odd
2 is even
3 is odd
4 is even
5 is the last
2 left
0 left
empty
```

`1..6` counts from 1 up to, but not including, 6. `break` leaves a loop and
`continue` skips to its next round. `if` gives a value, so you can put one after
`=`. Use `&&` for "and", `||` for "or" and `!` for "not".

## Functions

```vow
/// The price with tax, in cents.
vow with_tax(price: Int, percent: Int) -> Int {
    price + price * percent / 100
}

vow divide(a: Int, b: Int) -> Int
    expects b != 0
    promises result * b <= a
{
    a / b
}

vow main() uses Console {
    print("{with_tax(1000, 21)}")
    print("{1000.with_tax(21)}")
    print("{divide(17, 5)}")
}
```
```text
1210
1210
3
```

- Write the type of each parameter after `:`, and of the result after `->`.
- The last expression in a function is its result. `return` gives one earlier.
- `f(a, b)` and `a.f(b)` mean the same. Use whichever reads better.
- `expects` says what must be true before a call, and `promises` what is true
  after it. A program that breaks either stops there, with the place.
- `///` describes what follows. Your editor shows it when you point at the name.

## Promises about effects

A function has to say what it does to the world outside it:

```vow
vow shout(text: String) uses Console {
    print("{text}!")
}

vow double(n: Int) -> Int { n * 2 }

vow main() uses Console {
    shout("ready")
    print("{double(21)}")
}
```
```text
ready!
42
```

If you leave out `uses Console` on `shout`, Vow refuses to compile it. So when you
read `vow double(n: Int) -> Int`, you know that it only computes. It cannot touch
your files or the internet, and neither can anything it calls.

The effects are `Console`, `File`, `Clock`, `Env` (arguments and settings),
`Process` (other programs), `Thread`, `Network`, `Window` and `Foreign` (C code).

## Lists and maps

```vow
vow main() uses Console {
    var fruits = ["pear", "apple", "fig"]
    fruits.push("kiwi")
    print("{fruits.len()} fruits, the first is {fruits[0]}")
    fruits.sort()
    for i, fruit in fruits { print("{i}: {fruit}") }

    var ages: Map<String, Int> = new_map()
    ages.insert("Ada", 36)
    ages.insert("Alan", 41)
    print("{ages.get("Ada")} {ages.get("Bob")}")
    print("{ages.contains("Alan")} {ages.len()}")

    let empty: List<Int> = []
    print("{empty}")
}
```
```text
4 fruits, the first is pear
0: apple
1: fig
2: kiwi
3: pear
Some(36) None
true 2
[]
```

Counting starts at 0. An empty list needs its type written down, because there is
nothing in it to tell from. Reading past the end stops the program.

## Records

A record keeps values that belong together:

```vow
record Player {
    name: String
    health: Int
}

vow hit(player: edit Player, damage: Int) {
    player.health = max(player.health - damage, 0)
}

vow is_alive(player: Player) -> Bool { player.health > 0 }

vow main() uses Console {
    var hero = Player { name: "Robin", health: 20 }
    hit(edit hero, 15)
    print("{hero.name}: {hero.health}, alive: {hero.is_alive()}")
    hit(edit hero, 15)
    print("{hero}, alive: {hero.is_alive()}")
}
```
```text
Robin: 5, alive: true
Player { name: "Robin", health: 0 }, alive: false
```

`edit` says that a function changes what it is given. You write it in the call as
well, so you can always see where a value may change.

## Choices and `when`

A choice is one of several things:

```vow
choice Shape {
    Circle(Float)
    Box_(Float, Float)
    Dot
}

vow area(shape: Shape) -> Float {
    when shape {
        Circle(r) => 3.14 * r * r
        Box_(w, h) => w * h
        Dot => 0.0
    }
}

vow main() uses Console {
    for shape in [Circle(1.0), Box_(2.0, 3.0), Dot] {
        print("{shape}: {area(shape)}")
    }
    for n in 0..4 {
        print(when n {
            0 => "none"
            1 => "one"
            _ => "many"
        })
    }
}
```
```text
Circle(1.0): 3.14
Box_(2.0, 3.0): 6.0
Dot: 0.0
none
one
many
many
```

`when` must cover every case. If you add a shape later, the compiler shows you each
place that has to handle it. `_` means "anything else".

## When there is no answer

Vow has no null. Something that may be missing is an `Option`: `Some(value)` or
`None`.

```vow
vow find_long(words: List<String>, length: Int) -> Option<String> {
    for w in words { if w.len() >= length { return Some(w.clone()) } }
    None
}

vow main() uses Console {
    let words = ["sun", "planet", "galaxy"]
    when find_long(words, 5) {
        Some(w) => print("found {w}")
        None => print("nothing")
    }
    print(find_long(words, 9).unwrap_or("no such word"))
    print("{parse_int("42")} {parse_int("forty")}")
}
```
```text
found planet
no such word
Some(42) None
```

You cannot use the value without first saying what happens when it is missing.

## When something fails

Work that can fail gives a `Result`: `Ok(value)` or `Err(reason)`.

```vow
vow read_age(text: String) -> Result<Int, String> {
    let age = when parse_int(text) {
        Some(n) => n
        None => return Err("`{text}` is not a number")
    }
    if age < 0 { return Err("an age cannot be {age}") }
    Ok(age)
}

vow total(a: String, b: String) -> Result<Int, String> {
    Ok(read_age(a)? + read_age(b)?)
}

vow main() uses Console {
    print("{total("30", "12")}")
    print("{total("30", "twelve")}")
    when total("-1", "5") {
        Ok(n) => print("together {n}")
        Err(why) => print("sorry: {why}")
    }
}
```
```text
Ok(42)
Err("`twelve` is not a number")
sorry: an age cannot be -1
```

`?` means: if this failed, give that failure back to my caller, and otherwise go on
with the value. If you ignore a `Result`, the program does not compile.

## Who owns a value

This part is special to Vow and a few other languages. It is why Vow needs neither
a garbage collector nor manual clean-up.

Every value has one owner, and it is cleaned up when the owner is done. A function
can do three things with what you give it:

```vow
vow count(names: List<String>) -> Int { names.len() }

vow add(names: edit List<String>, name: String) { names.push(name.clone()) }

vow keep(names: take List<String>) -> String { names.join(" and ") }

vow main() uses Console {
    var names = ["Ada"]
    add(edit names, "Grace")
    print("{count(names)}")
    let spare = names.clone()
    print(keep(names))
    print("{spare}")
}
```
```text
2
Ada and Grace
["Ada", "Grace"]
```

| Written | The function | Afterwards |
|---|---|---|
| `List<String>` | looks at it | you still have it |
| `edit List<String>` | may change it | you still have it, changed |
| `take List<String>` | keeps it | it is gone for you |

After `keep(names)` you cannot use `names` any more, and the compiler says so if
you try. When you need it in two places, `.clone()` makes a copy. When a message
says that something "is only borrowed", a `.clone()` is usually the answer.

Numbers and `Bool` are simply copied, so none of this matters for them.

## Functions as values

A short function without a name is written `|x| ...`:

```vow
vow main() uses Console {
    let prices = [250, 1200, 80, 3000]
    let cheap = prices.filter(|p| p < 1000)
    let doubled = cheap.map(|p| p * 2)
    print("{cheap} {doubled}")
    print("{prices.fold(0, |sum, p| sum + p)}")

    var names = ["Charlie", "Al", "Beth"]
    names.sort_by(|a, b| a.len() < b.len())
    print("{names} {names.any(|n| n == "Al")}")

    var seen = 0
    prices.each(edit |p| if p > 500 { seen += 1 })
    print("{seen}")
}
```
```text
[250, 80] [500, 160]
4530
["Al", "Beth", "Charlie"] true
2
```

The last one starts with `edit`, because it changes a variable around it.

## Pacts

A pact lists functions that a type must have. A function can then work with every
type that keeps the pact:

```vow
pact Speaks {
    vow name(it: Self) -> String
    vow greet(it: Self) -> String { "{it.name()} says hello" }
}

record Dog { owner: String }
record Robot { number: Int }

Dog keeps Speaks {
    vow name(it: Self) -> String { "{it.owner}'s dog" }
}
Robot keeps Speaks {
    vow name(it: Self) -> String { "Robot {it.number}" }
    vow greet(it: Self) -> String { "BEEP {it.number}" }
}

vow greet_all<T: Speaks>(all: List<T>) uses Console {
    for one in all { print(one.greet()) }
}

vow main() uses Console {
    greet_all([Dog { owner: "Ada" }, Dog { owner: "Alan" }])
    greet_all([Robot { number: 7 }])
}
```
```text
Ada's dog says hello
Alan's dog says hello
BEEP 7
```

`<T: Speaks>` reads as "for any type T that keeps Speaks".

## A real program: a to-do list

This one keeps its list in a file. Save it as `todo.vow` and try
`vow run todo.vow add "buy milk"`, then `vow run todo.vow done 1`.

```vow
const FILE: String = "todo.txt"

record Item { text: String, done: Bool }

vow load() -> List<Item> uses File {
    let text = when read_file(FILE) { Ok(t) => t.clone(), Err(_) => return [] }
    var tasks: List<Item> = []
    for line in text.split("\n") {
        if line.len() < 3 { continue }
        tasks.push(Item { text: line.slice(2, line.len()), done: line[0] == 'x' })
    }
    tasks
}

vow save(tasks: List<Item>) -> Result<Unit, String> uses File {
    let lines = tasks.map(|t| "{if t.done { "x" } else { "-" }} {t.text}\n")
    write_file(FILE, lines.join(""))
}

vow show(tasks: List<Item>) uses Console {
    if tasks.len() == 0 { print("Nothing to do!") }
    for i, t in tasks { print("{i + 1}. [{if t.done { "x" } else { " " }}] {t.text}") }
}

vow main() -> Result<Unit, String> uses Console, Env, File {
    let words = args()
    var tasks = load()
    if words.len() == 2 && words[0] == "add" {
        tasks.push(Item { text: words[1].clone(), done: false })
        save(tasks)?
    } else if words.len() == 2 && words[0] == "done" {
        let n = parse_int(words[1]).unwrap_or(0)
        if n < 1 || n > tasks.len() { return Err("there is no task {words[1]}") }
        tasks[n - 1].done = true
        save(tasks)?
    }
    show(tasks)
    Ok(unit())
}
```
```text
Nothing to do!
```

`main` may give back a `Result`. If it is an `Err`, Vow prints the reason and the
program ends with an error code.

Ideas to try: remove a task, show only what is left, or sort by what is done.

## Threads

A thread lets work go on at the same time:

```vow
vow count_primes(from: Int, to: Int) -> Int {
    var found = 0
    for n in from..to {
        var prime = n > 1
        for d in 2..n {
            if d * d > n { break }
            if n % d == 0 { prime = false }
        }
        if prime { found += 1 }
    }
    found
}

vow main() uses Console, Thread {
    let first = spawn count_primes(0, 10000)
    let second = count_primes(10000, 20000)
    print("{first.wait() + second}")

    var squares = [1, 2, 3, 4]
    for x in parallel edit squares { x *= x }
    print("{squares}")
}
```
```text
2262
[1, 4, 9, 16]
```

`spawn` starts a thread and `wait` gives its result. `for ... in parallel` spreads
a loop over all processor cores. Two threads can never change the same value at
once, because the compiler does not accept such a program.

## Several files, the library and packages

`import` brings in what another file defines:

```
import "shapes.vow"        // a file next to this one
import "std:json"          // part of the standard library
import "pkg:colors"        // a package someone shared
```

[library.md](library.md) lists what the library has. A program that uses it:

```vow
import "std:json"

vow main() uses Console {
    when parse_json("\{\"name\": \"Vow\", \"tags\": [1, 2]\}") {
        Ok(data) => print("{data.text_at("name")} has {data.at("tags").items().len()} tags")
        Err(why) => print(why)
    }
}
```
```text
Vow has 2 tags
```

A package is a Git repository with a `.vow` file of the same name in it. To use one:

```
vow add github.com/someone/colors
```

This also tells you what the package can do, such as "it can use: File". A package
is still someone else's code, so look at it before you rely on it. `vow.json`
lists your packages and `vow-lock.json` the exact versions. Keep both, and
`vow install` gets the same ones on another computer.

To share your own, put your files in a public Git repository, with the main one
named after the package. Add a tag such as `v1.0` so that others can ask for
`@v1.0`.

## Finding mistakes

Errors say where the problem is, and often what to do about it:

```
error: unknown name `scroe`
 --> main.vow:4:12
  |
4 |     print("{scroe}")
  |             ^^^^^
  = help: did you mean `score`?
```

When a program runs but does the wrong thing, stop it halfway and look around. In
your editor, click left of a line number and press the bug button. Or in a
terminal:

```
vow debug main.vow
break main.vow:4
run
print score
next
```

Debugging needs GDB, so it is not available on a Mac yet.

**What now?** `examples/` has more programs, and [reference.md](reference.md)
describes everything briefly. The best way to learn is to make something small that
you want to have.
