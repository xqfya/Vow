# What stays the same

Programs should not break because Vow got better. This is what you can count on,
starting with version 0.4.

## Version numbers

- **0.4.1 after 0.4.0**: fixes and additions. What compiled still compiles and does
  the same.
- **0.5.0 after 0.4.x**: may change the language. Every change that can break a
  program is in [CHANGELOG.md](../CHANGELOG.md), with what to write instead.
- **1.0**: from then on, only 2.0 could break a program.

`vow --version` shows which one you have.

## What this covers

- The language as [guide.md](guide.md) and [reference.md](reference.md) describe it.
- The names, parameters, results and effects of what [library.md](library.md) lists.
- The commands and options, `vow.json` and `vow-lock.json`.

## What it does not cover

- The wording of messages, the C and LLVM IR that Vow generates, and speed.
- Bugs. A program that relied on one may have to change.
- Safety. If a program was accepted that can corrupt memory or race, a fix may
  reject it, even in a 0.4.x version.
- `lib/window.vow`, `lib/vault64.vow` and `vow lsp`, which are still settling.

## How it is kept

`tests/stable/` holds programs from the guide of each version, with what they print.
They are never edited, and every test run has to pass them. `tests/docs.py --freeze
0.5` adds those of a new version. A change that breaks one waits for the next 0.x,
which then moves that program out and says so in the changelog.

There is no 1.0 yet because too few people have used Vow. It takes real programs by
others to find out what is wrong with a language.
