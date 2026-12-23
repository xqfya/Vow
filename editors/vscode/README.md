# Vow for VS Code, Cursor and similar editors

Completion, errors as you type, go to definition, references, hover, argument help,
an outline, highlighting, snippets, and buttons to run and debug `.vow` files.
`python editors/install.py` adds it to every such editor you have.

The compiler is found through the `vow.path` setting, then `PATH`, then
`windows/install.ps1`. It has to be the one written in Vow (`vow.exe`, or `vow`); with
an older one, errors appear when you save. Checking, running and debugging are off in
untrusted workspaces.

Debugging needs GDB 14 or newer, found on `PATH` or through `vow.gdbPath`. A program
that asks for input needs `"externalConsole": true` in its launch settings (Windows).
