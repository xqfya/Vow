# Changes

## 0.4.0

New:

- **Help while typing**: `vow lsp` gives editors completion, errors, hover, go to
  definition, references, an outline and argument help. The extension uses it.
- **Debugging**: `vow debug file.vow`, and a debug button in the editor. Shows Vow
  lines, names and values. Needs GDB.
- **Packages**: `vow new`, `add`, `remove`, `install` and `update`, straight from Git.
- **Linux**: everything but windows works there, tested with GCC on x86-64. Mac
  support is written but has not been run.
- `import "std:json"` finds the standard library from anywhere.
- `lib/files.vow`: folders, moving files, and raw input and output.
- LLVM: C records can be passed by value on every system.
- A guide, a reference, a list of the library, and [rules](docs/stability.md) about
  what may change.

Changed:

- `make_dirs`, `list_dir` and the like moved from `system.vow` to `files.vow`, which
  `system.vow` imports. Nothing to do.
- Packages, files below a folder called `packages`, cannot use files outside their
  own folder.

## 0.3.0 and before

Threads, closures, pacts, encrypted programs, calling C, and the LLVM backend.
