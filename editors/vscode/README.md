# Vow for VS Code, Cursor and similar editors

Highlighting, snippets, a Run button, and compiler errors when you open or save a
`.vow` file. `python editors/install.py` adds it to every such editor you have.

The compiler is found through the `vow.path` setting, then `PATH`, then
`windows/install.ps1`. Checking and running are off in untrusted workspaces.
