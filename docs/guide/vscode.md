# VS Code extension

The 9to5 Language Support extension adds a language server, syntax highlighting, formatting, and schedule commands to Visual Studio Code for `.9t5` files.

## Install

After the extension is published, install [9to5 Language Support from the Visual Studio Marketplace](https://marketplace.visualstudio.com/items?itemName=nauja.9to5-vscode), or search for its name in the Extensions view. The extension supports VS Code 1.85 and later.

For local development, open `editors/vscode-9to5` in VS Code and press **F5**. The Extension Development Host opens with the repository's `public/examples` folder available to try.

## Use the extension

Open a `.9t5` file to start the language server. It validates source with the 9to5 parser and compiler, and provides completions, instruction/type hover help, go-to-definition, find references, document symbols, and formatting. Syntax highlighting covers instructions, types, labels, fields, comments, strings, dates, and times. **Format Document** (`Shift+Alt+F` on Windows/Linux, `Shift+Option+F` on macOS, depending on your keybindings) and **9to5: Format Schedule** both use the language formatter.

The Command Palette provides all of these commands. Run, Pack, Pack as PNG, and BF to 9to5 appear in the editor title menu for `.bf` and `.ook` files. Run, Pack, and Pack as PNG appear for `.9t5` files. Run and Pack as PNG also appear for `.9t5c` packages; Run appears for PNG calendars too. Unpack Calendar appears for `.9t5c` and `.png` files.

- **9to5: Run Schedule** runs a saved `.9t5`, `.bf`, or `.ook` source, `.9t5c` package, or PNG calendar in the integrated terminal.
- **9to5: Pack Schedule** packages an active `.9t5`, `.bf`, or `.ook` source as `<filename-slug>.9t5c` beside the source file.
- **9to5: Pack Schedule as PNG** writes `<filename-slug>.png` beside an active `.9t5`, `.bf`, `.ook`, or `.9t5c` file with the calendar embedded.
- **9to5: BF to 9to5** converts an active `.bf` or `.ook` file to `<filename-slug>.9t5` using the CLI's `convert` command, then opens the result.
- **9to5: Schedule Info** displays the normal CLI info report for a source schedule or calendar in the 9to5 Info output panel.
- **9to5: Schedule Info (Full)** displays ROM and RAM details, program and program map, types, labels, metadata, and events grouped by schedule in the output panel.
- **9to5: Unpack Calendar** extracts the source schedules embedded in a `.9t5c` or PNG calendar into a folder you choose. With a `.9t5c` or `.png` file active, it uses that file; otherwise it prompts you to select one.
- **9to5: Format Schedule** formats the current schedule in the editor.
- **9to5: Update CLI** downloads the latest CLI if the extension manages it.

The extension downloads the separate `9to5-analyzer` executable from the project's [GitHub releases](https://github.com/Nauja/9to5/releases) the first time you open a `.9t5` file. It downloads the full `9to5` CLI the first time you run a schedule command. Both are cached in VS Code's global extension storage. Automatic downloads are supported on Linux x86-64, macOS Apple Silicon, and Windows x86-64. Set **9to5: Analyzer Path** or **9to5: Cli Path** to use existing executables. The extension needs network access to GitHub for initial downloads and CLI updates.

To use an existing CLI instead, set **9to5: Cli Path** in VS Code settings to its executable path. If your schedule imports dependencies from a schedule home directory, set `NINETO5_HOME` in the environment from which VS Code is launched. The extension runs the CLI with the saved schedule's directory as its working directory.

See [schedule source format](source-format.md) and [usage](usage.md) for the language and CLI details.
