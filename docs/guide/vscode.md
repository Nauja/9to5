# VS Code extension

The 9to5 Calendar Programming extension adds a language server, syntax highlighting, formatting, and schedule commands to Visual Studio Code for `.9t5` files.

![The 9to5 Visual Studio Code extension showing a debug session](/news/2026-12-06-release-0-2-0/vscode-debug.jpg)

## Install

Install [9to5 Calendar Programming from the Visual Studio Marketplace](https://marketplace.visualstudio.com/items?itemName=nauja.9to5-vscode), or search for its name in the Extensions view. The extension supports VS Code 1.85 and later.

![9to5 Calendar Programming listed in the Visual Studio Code Marketplace](/news/2026-12-06-release-0-2-0/vscode-extension.jpg)

For local development, open `editors/vscode-9to5` in VS Code and press **F5**. The Extension Development Host opens the repository root; choose a `.9t5` file under `public/examples` to try the extension.

## Use the extension

Open a `.9t5` file to start the language server. It validates source with the 9to5 parser and compiler, and provides completions, instruction/type hover help, go-to-definition, find references, document symbols, and formatting. Syntax highlighting covers instructions, types, labels, fields, comments, strings, dates, and times. **Format Document** (`Shift+Alt+F` on Windows/Linux, `Shift+Option+F` on macOS, depending on your keybindings) and **9to5: Format Schedule** both use the language formatter.

Open a `.9t5c` package to see its embedded entry schedule in a read-only editor with syntax highlighting and hover help. Packages built with `--no-source` report that the entry source is unavailable. Use **9to5: Unpack Calendar** to extract editable copies of the packaged sources.

The Command Palette provides all of these commands. Run, Pack, Pack as PNG, and BF to 9to5 appear in the editor title menu for `.bf` and `.ook` files. Run, Pack, and Pack as PNG appear for `.9t5` files. Run and Pack as PNG also appear for `.9t5c` packages; Run appears for PNG calendars too. Unpack Calendar appears for `.9t5c` and `.png` files.

- **9to5: Run Schedule** runs a saved `.9t5`, `.bf`, or `.ook` source, `.9t5c` package, or PNG calendar in the integrated terminal.
- **9to5: Debug Schedule** starts a native VS Code debug session for the active `.9t5` schedule or `.9t5c` package. This command is also available in the editor title menu.
- **9to5: Pack Schedule** packages an active `.9t5`, `.bf`, or `.ook` source as `<filename-slug>.9t5c` beside the source file.
- **9to5: Pack Schedule as PNG** writes `<filename-slug>.png` beside an active `.9t5`, `.bf`, `.ook`, or `.9t5c` file with the calendar embedded.
- **9to5: BF to 9to5** converts an active `.bf` or `.ook` file to `<filename-slug>.9t5` using the CLI's `convert` command, then opens the result.
- **9to5: Schedule Info** displays the normal CLI info report for a source schedule or calendar in the 9to5 Info output panel.
- **9to5: Schedule Info (Full)** displays ROM and RAM details, plus types, labels, metadata, and events grouped by schedule in the output panel.
- **9to5: Unpack Calendar** extracts the source schedules embedded in a `.9t5c` or PNG calendar into a folder you choose. With a `.9t5c` or `.png` file active, it uses that file; otherwise it prompts you to select one.
- **9to5: Format Schedule** formats the current schedule in the editor.
- **9to5: Update CLI** downloads the latest CLI if the extension manages it.

The extension downloads the separate `9to5-analyzer` executable from the project's [GitHub releases](https://github.com/Nauja/9to5/releases) the first time you open a `.9t5` file. It downloads the full `9to5` CLI the first time you run a schedule command. Both are cached in VS Code's global extension storage. Automatic downloads are supported on Linux x86-64, macOS Apple Silicon, and Windows x86-64. Set **9to5: Analyzer Path** or **9to5: Cli Path** to use existing executables. The extension needs network access to GitHub for initial downloads and CLI updates.

To use an existing CLI instead, set **9to5: Cli Path** in VS Code settings to its executable path. The opened workspace folder is the default schedule home for imports. Set **9to5: Home Path** to override it with the directory containing the `schedules` folder. The selected path is passed as `NINETO5_HOME` to the language server, CLI commands, and debug sessions; `${workspaceFolder}` selects the repository root here. The CLI also runs with the saved entry schedule's directory as its working directory.

## Debug a schedule

Open the entry `.9t5` file and click the gutter beside an instruction to set a breakpoint. Start **9to5: Debug Schedule** or choose **9to5** and **Debug Current Schedule** in **Run and Debug**. Use the standard debug toolbar to continue, pause, or step. The **Call Stack** and **Variables** panes show the current source location and machine state, and the Debug Console displays program output. Expand **Data Labels** under **Variables** to see values from live calendar memory each time execution pauses. In **Watch**, enter a data-label name such as `Value`, a qualified name such as `Helpers.Value`, a record field such as `Position.x`, or a label reference such as `&Message` to inspect its U14 address. Expand **Operand Stack** to see values from top to bottom, the value count, and the number of U7 RAM bytes occupied, including type tags.

Breakpoints are verified against executable lines in the entry schedule. When stepping into an imported schedule, VS Code shows its source from the compiled package when available. Set `stopOnEntry` in the launch configuration to pause before execution, and set `input` to supply program input.

To debug a `.9t5c`, set breakpoints in its read-only entry source and launch **9to5: Debug Schedule**. The debugger runs the packaged bytecode and uses its embedded source map to locate instructions. Both the entry source and source map must be present in the package.

The debugger requires a CLI that supports `9to5 debug-adapter`. Update the managed CLI with **9to5: Update CLI** once a compatible release is available, or build the CLI from this checkout and set **9to5: Cli Path** to the resulting executable.

See [schedule source format](source-format.md) and [usage](usage.md) for the language and CLI details.
