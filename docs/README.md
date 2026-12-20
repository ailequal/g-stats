# g-stats documentation

**Using g-stats**

| Document | What it covers |
| --- | --- |
| [installation.md](installation.md) | The supported setup, installing from a release or from source (with or without `just`), verifying a download, updating, uninstalling |
| [configuration.md](configuration.md) | The `config.toml` file: where it is, how to change it (no restart needed), every option, examples |
| [troubleshooting.md](troubleshooting.md) | What to do when the extension does not appear or misbehaves |

**How it is built**

| Document | What it covers |
| --- | --- |
| [architecture.md](architecture.md) | The two processes, their responsibilities, lifecycle and repository layout |
| [decisions.md](decisions.md) | The choices that shape g-stats: why each was made and what it costs |
| [ui.md](ui.md) | Top bar and dropdown design: what is shown, how, and why |
| [data-sources.md](data-sources.md) | Which `/proc` and `/sys` files (and, for the battery and power mode, which D-Bus services) feed each value, how they are computed, and what they cost |
| [protocol.md](protocol.md) | The JSON-lines protocol between the daemon and the extension |
| [performance.md](performance.md) | Budgets, design rules and measurements |

**Working on it**

| Document | What it covers |
| --- | --- |
| [development.md](development.md) | Tools, everyday commands, test shells, the tests, debugging, CI and releases, the release checklist, conventions, ideas for later |
