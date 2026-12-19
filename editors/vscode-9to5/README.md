# 9to5 Calendar Programming for VS Code

This extension provides language-server features, syntax highlighting, formatting, and schedule commands for `.9t5` files.

## Features

- Recognizes `.9t5` files and highlights comments, strings, types, instructions, labels, dates, and times.
- Opens `.9t5c` packages in a read-only, syntax-highlighted preview of the embedded entry schedule.
- The 9to5 analyzer reports parser and compiler diagnostics and provides completion, hover help, go-to-definition, find references, document symbols, and formatting.
- Provides the 9to5 CLI formatter through VS Code's **Format Document** command.
- **9to5: Run Schedule** runs an active `.9t5`, `.bf`, `.ook`, `.9t5c`, or PNG calendar in the integrated terminal.
- **9to5: Debug Schedule** starts a VS Code debug session for the active `.9t5` file. Set gutter breakpoints on executable instructions in that file, then use the standard Continue, Pause, and Step controls. Inspect the call stack and machine state in **Run and Debug**, and read program output in the Debug Console. The extension starts the debug adapter process automatically; no adapter command needs to be run manually.
- **9to5: Pack Schedule** packages an active `.9t5`, `.bf`, or `.ook` source as `<filename-slug>.9t5c` beside the source file.
- **9to5: Pack Schedule as PNG** writes a calendar PNG with the package embedded from an active `.9t5`, `.bf`, `.ook`, or `.9t5c` file, using the same filename slug.
- **9to5: BF to 9to5** converts an active `.bf` or `.ook` file to `<filename-slug>.9t5` and opens the result.
- **9to5: Schedule Info** displays the normal CLI info report for a source schedule or calendar.
- **9to5: Schedule Info (Full)** displays the expanded report, including the program, types, labels, metadata, and events.
- **9to5: Unpack Calendar** extracts `.9t5` source files from a `.9t5c` package or PNG calendar.
- **9to5: Format Schedule** formats the active saved schedule and updates the editor buffer.
- **9to5: Update CLI** downloads the latest CLI release when the extension manages the executable.

The first time you open a `.9t5` file, the extension downloads the `9to5-analyzer` executable from the matching GitHub release. It uses that process for both language features and debugging. The first time you run a schedule command, it downloads the full `9to5` CLI. Both are cached in VS Code's extension storage. Automatic downloads are available for Linux x86-64, macOS Apple Silicon, and Windows x86-64. Set `9to5.analyzerPath` or `9to5.cliPath` in VS Code settings to use existing executables. A custom analyzer must support debugging as well as language-server features. The opened workspace folder is the default schedule home for resolving shared dependencies. Set `9to5.homePath` to override it with another directory containing a `schedules` folder; for example, `${workspaceFolder}` selects this repository's schedules. This setting applies to the language server, CLI commands, and debug sessions.

## Development

Open this directory in VS Code and press **F5** to install the extension's dependencies, bundle it, and launch an Extension Development Host with the repository root open. Choose a `.9t5` file under `public/examples` to try the language server and commands. If you launch the host from the command line, run `npm ci` and `npm run bundle` in this directory first.

## Publishing

The GitHub Actions workflow publishes this extension to the Visual Studio Marketplace when a GitHub Release is published, or manually from the Actions tab with a release tag. Before publishing, bump `version` in `package.json` and create a release with the matching `v<version>` tag (for example, `v0.1.0`). Configure a Trusted Publishing policy for this repository and `.github/workflows/vscode-extension.yml` in the Marketplace publisher settings. The workflow uses GitHub Actions OIDC and does not need a `VSCE_PAT` secret.

## License

MIT. See the repository license.
