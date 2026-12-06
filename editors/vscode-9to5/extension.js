const vscode = require('vscode');
const path = require('path');
const fs = require('fs');
const https = require('https');
const { spawn } = require('child_process');

const PACKAGE_SOURCE_SCHEME = 'nineto5-package-source';

function quote(value) {
  if (process.platform === 'win32') {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return `'${value.replace(/'/g, "'\\''")}'`;
}

async function currentSchedule() {
  const editor = vscode.window.activeTextEditor;
  if (!editor) {
    vscode.window.showErrorMessage('Open a 9to5 schedule first.');
    return undefined;
  }
  if (editor.document.languageId !== '9to5' || editor.document.uri.scheme !== 'file' || editor.document.isUntitled) {
    vscode.window.showErrorMessage('Save and open a .9t5 schedule first.');
    return undefined;
  }
  if (editor.document.isDirty && !(await editor.document.save())) return undefined;
  return editor.document.uri.fsPath;
}

function activeFileUri() {
  const input = vscode.window.tabGroups.activeTabGroup?.activeTab?.input;
  if (input instanceof vscode.TabInputCustom) return input.uri;
  const editor = vscode.window.activeTextEditor;
  if (editor) {
    const uri = editor.document.uri;
    return uri.scheme === PACKAGE_SOURCE_SCHEME ? uri.with({ scheme: 'file' }) : uri;
  }
  return input?.uri;
}

function currentDebugProgram() {
  const uri = activeFileUri();
  if (uri && path.extname(uri.fsPath).toLowerCase() === '.9t5c') return uri.fsPath;
  return currentSchedule();
}

async function currentCalendar(extensions, promptLabel) {
  const activeUri = activeFileUri();
  const activeExtension = activeUri ? path.extname(activeUri.fsPath).toLowerCase() : '';
  if (activeUri && extensions.includes(activeExtension)) {
    const editor = vscode.window.activeTextEditor;
    if (activeExtension !== '.png' && editor?.document.uri.toString() === activeUri.toString()
        && editor.document.isDirty && !(await editor.document.save())) return undefined;
    return activeUri.fsPath;
  }

  const selected = await vscode.window.showOpenDialog({
    canSelectMany: false,
    canSelectFiles: true,
    canSelectFolders: false,
    openLabel: promptLabel,
    filters: { '9to5 schedules and calendars': extensions.map(ext => ext.slice(1)) },
  });
  return selected?.[0]?.fsPath;
}

function binaryAsset(kind) {
  const prefix = kind === 'analyzer' ? '9to5-analyzer' : '9to5';
  if (process.platform === 'win32' && process.arch === 'x64') return `${prefix}-windows-x86_64.exe`;
  if (process.platform === 'darwin' && process.arch === 'arm64') return `${prefix}-macos-aarch64`;
  if (process.platform === 'linux' && process.arch === 'x64') return `${prefix}-linux-x86_64`;
  throw new Error(`Automatic 9to5 ${kind} installation is not available for ${process.platform}/${process.arch}. Set 9to5.${kind === 'analyzer' ? 'analyzerPath' : 'cliPath'} to an installed executable.`);
}

function downloadFile(url, destination, progress, redirects = 0) {
  return new Promise((resolve, reject) => {
    const parsedUrl = new URL(url);
    if (parsedUrl.protocol !== 'https:') {
          reject(new Error('The 9to5 download redirected to a non-HTTPS URL.'));
      return;
    }

    const request = https.get(parsedUrl, { headers: { 'User-Agent': '9to5-vscode-extension' } }, response => {
      const status = response.statusCode || 0;
      if (status >= 300 && status < 400 && response.headers.location) {
        response.resume();
        if (redirects >= 10) {
          reject(new Error('Too many redirects while downloading 9to5.'));
          return;
        }
        const nextUrl = new URL(response.headers.location, parsedUrl);
        if (nextUrl.hostname !== 'github.com' && !nextUrl.hostname.endsWith('.githubusercontent.com')) {
          reject(new Error(`Unexpected 9to5 download host: ${nextUrl.hostname}`));
          return;
        }
        downloadFile(nextUrl.href, destination, progress, redirects + 1).then(resolve, reject);
        return;
      }
      if (status !== 200) {
        response.resume();
        reject(new Error(`The 9to5 download returned HTTP ${status}.`));
        return;
      }

      const total = Number(response.headers['content-length']) || 0;
      let received = 0;
      let reported = 0;
      const output = fs.createWriteStream(destination);
      response.on('data', chunk => {
        received += chunk.length;
        if (total > 0) {
          const next = Math.min(100, Math.floor(received / total * 100));
          if (next > reported) {
            progress.report({ message: `${next}%`, increment: next - reported });
            reported = next;
          }
        }
      });
      response.on('error', error => output.destroy(error));
      output.on('error', reject);
      output.on('finish', () => output.close(resolve));
      response.pipe(output);
    });
    request.setTimeout(30000, () => request.destroy(new Error('Timed out downloading 9to5.')));
    request.on('error', reject);
  });
}

async function executablePath(context, kind) {
  const setting = kind === 'analyzer' ? 'analyzerPath' : 'cliPath';
  const configured = vscode.workspace.getConfiguration('9to5').get(setting, '');
  if (configured.trim()) return configured.trim();

  const asset = binaryAsset(kind);
  const binDir = path.join(context.globalStorageUri.fsPath, 'bin');
  const binary = path.join(binDir, asset);
  try {
    if ((await fs.promises.stat(binary)).isFile()) return binary;
  } catch (_) {
    // Install the binary on first use.
  }

  await fs.promises.mkdir(binDir, { recursive: true });
  const temporary = `${binary}.download`;
  try {
    return await vscode.window.withProgress({
      location: vscode.ProgressLocation.Notification,
      title: `Downloading the 9to5 ${kind === 'analyzer' ? 'language server' : 'CLI'}`,
      cancellable: false,
    }, async progress => {
      progress.report({ message: 'Connecting to GitHub…' });
      await downloadFile(`https://github.com/Nauja/9to5/releases/latest/download/${asset}`, temporary, progress);
      if (process.platform !== 'win32') await fs.promises.chmod(temporary, 0o755);
      await fs.promises.rename(temporary, binary);
      return binary;
    });
  } catch (error) {
    await fs.promises.rm(temporary, { force: true }).catch(() => {});
    throw error;
  }
}

function cliPath(context) {
  return executablePath(context, 'cli');
}

function analyzerPath(context) {
  return executablePath(context, 'analyzer');
}

function scheduleHomePath() {
  const configuredHome = vscode.workspace.getConfiguration('9to5').get('homePath', '').trim();
  const workspace = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  const home = configuredHome || workspace;
  if (!home) return undefined;
  const expanded = home.replaceAll('${workspaceFolder}', workspace || '');
  return path.isAbsolute(expanded)
    ? expanded
    : path.resolve(workspace || process.cwd(), expanded);
}

function scheduleEnvironment() {
  const home = scheduleHomePath();
  return { ...process.env, ...(home ? { NINETO5_HOME: home } : {}) };
}

function scheduleHomeEnvironment() {
  const home = scheduleHomePath();
  return home ? { NINETO5_HOME: home } : undefined;
}

function reportInstallError(error) {
  vscode.window.showErrorMessage(`Could not install or start 9to5: ${error.message}`);
}

function runCli(executable, args, cwd) {
  return new Promise((resolve, reject) => {
    const child = spawn(executable, args, { cwd, env: scheduleEnvironment(), shell: false });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', data => { stdout += data.toString(); });
    child.stderr.on('data', data => { stderr += data.toString(); });
    child.on('error', reject);
    child.on('close', code => {
      if (code === 0) resolve({ stdout, stderr });
      else reject(new Error(stderr.trim() || `9to5 exited with code ${code}.`));
    });
  });
}

async function formatSource(context, executable, source, sourceName) {
  await fs.promises.mkdir(context.globalStorageUri.fsPath, { recursive: true });
  const tempDir = await fs.promises.mkdtemp(path.join(context.globalStorageUri.fsPath, 'format-'));
  try {
    const basename = path.basename(sourceName) || 'schedule.9t5';
    const input = path.join(tempDir, basename);
    const output = path.join(tempDir, `formatted-${basename}`);
    await fs.promises.writeFile(input, source, 'utf8');
    try {
      await runCli(executable, ['format', input, '--output', output], tempDir);
    } catch (error) {
      throw new Error(error.message.replaceAll(input, sourceName));
    }
    return await fs.promises.readFile(output, 'utf8');
  } finally {
    await fs.promises.rm(tempDir, { recursive: true, force: true });
  }
}

async function startLanguageServer(context) {
  const { LanguageClient } = require('vscode-languageclient/node');
  const serverOptions = {
    command: await analyzerPath(context),
    args: [],
    options: {
      cwd: vscode.workspace.workspaceFolders?.[0]?.uri.fsPath,
      env: scheduleEnvironment(),
    },
  };
  const languageClient = new LanguageClient(
    '9to5-language-server',
    '9to5 Language Server',
    serverOptions,
    { documentSelector: [
      { scheme: 'file', language: '9to5' },
      { scheme: PACKAGE_SOURCE_SCHEME, language: '9to5' },
    ] },
  );
  context.subscriptions.push(languageClient);
  await languageClient.start();
}

function packagePreviewMessage(message) {
  const escaped = message.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
</head>
<body><p>${escaped}</p></body>
</html>`;
}

async function readPackageSource(context, file) {
  const executable = await cliPath(context);
  const storage = context.globalStorageUri.fsPath;
  await fs.promises.mkdir(storage, { recursive: true });
  const directory = await fs.promises.mkdtemp(path.join(storage, 'package-source-'));
  try {
    await runCli(executable, ['unpack', file, '--output', directory], path.dirname(file));
    try {
      return await fs.promises.readFile(path.join(directory, 'schedule.9t5'));
    } catch (error) {
      if (error.code === 'ENOENT') {
        throw vscode.FileSystemError.Unavailable('This package does not contain entry schedule source text.');
      }
      throw error;
    }
  } finally {
    await fs.promises.rm(directory, { recursive: true, force: true });
  }
}

function activate(context) {
  const sourceChanges = new vscode.EventEmitter();
  const sourceFileSystem = vscode.workspace.registerFileSystemProvider(PACKAGE_SOURCE_SCHEME, {
    onDidChangeFile: sourceChanges.event,
    watch() { return new vscode.Disposable(() => {}); },
    stat(uri) { return vscode.workspace.fs.stat(uri.with({ scheme: 'file' })); },
    readFile(uri) { return readPackageSource(context, uri.fsPath); },
    readDirectory() { throw vscode.FileSystemError.NoPermissions(); },
    createDirectory() { throw vscode.FileSystemError.NoPermissions(); },
    writeFile() { throw vscode.FileSystemError.NoPermissions(); },
    delete() { throw vscode.FileSystemError.NoPermissions(); },
    rename() { throw vscode.FileSystemError.NoPermissions(); },
  }, { isReadonly: true });

  const packageSource = vscode.window.registerCustomEditorProvider('9to5.packageSource', {
    openCustomDocument(uri) {
      return { uri, dispose() {} };
    },
    async resolveCustomEditor(document, panel, token) {
      panel.webview.html = packagePreviewMessage('Loading entry schedule…');
      try {
        const uri = document.uri.with({ scheme: PACKAGE_SOURCE_SCHEME });
        const source = await vscode.workspace.openTextDocument(uri);
        if (token.isCancellationRequested) return;
        const editorDocument = await vscode.languages.setTextDocumentLanguage(source, '9to5');
        if (token.isCancellationRequested) return;
        await vscode.window.showTextDocument(editorDocument, {
          viewColumn: panel.viewColumn,
          preserveFocus: !panel.active,
        });
        if (!token.isCancellationRequested) panel.dispose();
      } catch (error) {
        if (!token.isCancellationRequested) {
          panel.webview.html = packagePreviewMessage(`Could not read the entry schedule. ${error.message}`);
        }
      }
    },
  }, { supportsMultipleEditorsPerDocument: true });

  const run = vscode.commands.registerCommand('9to5.runSchedule', async () => {
    try {
      const file = await currentCalendar(['.9t5', '.b', '.bf', '.ook', '.9t5c', '.png'], 'Run Schedule');
      if (!file) return;
      const executable = await cliPath(context);

      const terminal = vscode.window.createTerminal({
        name: `9to5: ${path.basename(file)}`,
        cwd: path.dirname(file),
        env: scheduleHomeEnvironment(),
      });
      terminal.show();
      terminal.sendText(`${quote(executable)} run ${quote(file)}`);
    } catch (error) {
      reportInstallError(error);
    }
  });

  const debug = vscode.commands.registerCommand('9to5.debugSchedule', async () => {
    const program = await currentDebugProgram();
    if (program) {
      await vscode.debug.startDebugging(vscode.workspace.getWorkspaceFolder(vscode.Uri.file(program)), {
        type: '9to5',
        request: 'launch',
        name: `Debug ${path.basename(program)}`,
        program,
      });
    }
  });

  const debugConfiguration = vscode.debug.registerDebugConfigurationProvider('9to5', {
    async resolveDebugConfiguration(_folder, configuration) {
      if (configuration.type) return configuration;
      const program = await currentDebugProgram();
      if (!program) return undefined;
      return { type: '9to5', request: 'launch', name: 'Debug 9to5 Schedule', program };
    },
    async resolveDebugConfigurationWithSubstitutedVariables(_folder, configuration) {
      const extension = path.extname(configuration.program ?? '').toLowerCase();
      if (extension === '.9t5c') {
        const source = vscode.Uri.file(configuration.program).with({ scheme: PACKAGE_SOURCE_SCHEME });
        return { ...configuration, packageSourceUri: source.toString() };
      }
      if (extension !== '.9t5') {
        vscode.window.showErrorMessage('Select a .9t5 schedule or .9t5c package to debug.');
        return undefined;
      }
      const editor = vscode.window.activeTextEditor;
      if (editor?.document.uri.fsPath === configuration.program
          && editor.document.isDirty && !(await editor.document.save())) {
        return undefined;
      }
      return configuration;
    },
  });
  const debugAdapter = vscode.debug.registerDebugAdapterDescriptorFactory('9to5', {
    async createDebugAdapterDescriptor(session) {
      const executable = await cliPath(context);
      const cwd = path.dirname(session.configuration.program);
      try {
        await runCli(executable, ['debug-adapter', '--help'], cwd);
      } catch (error) {
        throw new Error(`The configured 9to5 CLI could not start the debug adapter. Update the CLI or build it from this checkout. ${error.message}`);
      }
      return new vscode.DebugAdapterExecutable(executable, ['debug-adapter'], {
        cwd,
        env: scheduleEnvironment(),
      });
    },
  });

  const packSchedule = async (asPng = false) => {
    const file = asPng
      ? await currentCalendar(['.9t5', '.b', '.bf', '.ook', '.9t5c'], 'Pack Schedule as PNG')
      : await currentCalendar(['.9t5', '.b', '.bf', '.ook'], 'Pack Schedule');
    if (!file) return;
    const parsed = path.parse(file);
    const output = path.join(parsed.dir, `${parsed.name}${asPng ? '.png' : '.9t5c'}`);

    let executable;
    try {
      executable = await cliPath(context);
    } catch (error) {
      reportInstallError(error);
      return;
    }

    const channel = vscode.window.createOutputChannel('9to5');
    channel.show(true);
    channel.appendLine(`Packing ${file} to ${output}`);
    // Pass the destination explicitly so the extension and CLI cannot disagree
    // about the output location (the CLI otherwise derives it from the input).
    const args = ['pack', file, '--output', output];
    if (asPng) args.push('--png');
    const child = spawn(executable, args, {
      cwd: path.dirname(file),
      env: scheduleEnvironment(),
      shell: false,
    });
    child.stdout.on('data', data => channel.append(data.toString()));
    child.stderr.on('data', data => channel.append(data.toString()));
    child.on('error', error => {
      channel.appendLine(error.message);
      vscode.window.showErrorMessage(`Could not start the 9to5 CLI: ${error.message}`);
    });
    child.on('close', async code => {
      if (code === 0) {
        try {
          const stat = await fs.promises.stat(output);
          if (!stat.isFile()) throw new Error('the output path is not a file');
        } catch (error) {
          channel.appendLine(`CLI exited successfully but did not create ${output}: ${error.message}`);
          vscode.window.showErrorMessage(`9to5 did not create ${path.basename(output)}. See the 9to5 output.`);
          return;
        }
        channel.appendLine(`Packed to ${output}`);
        vscode.window.showInformationMessage(`Packed schedule to ${path.basename(output)}.`);
        if (asPng) {
          await vscode.commands.executeCommand('vscode.open', vscode.Uri.file(output), { preview: true });
        }
      } else {
        channel.appendLine(`Packing failed with exit code ${code}.`);
        vscode.window.showErrorMessage(`9to5 packing failed (exit code ${code}). See the 9to5 output.`);
      }
    });
  };

  const pack = vscode.commands.registerCommand('9to5.packSchedule', () => packSchedule());
  const packPng = vscode.commands.registerCommand('9to5.packSchedulePng', () => packSchedule(true));

  const convertBfTo9to5 = vscode.commands.registerCommand('9to5.convertBfTo9to5', async () => {
    const file = await currentCalendar(['.b', '.bf', '.ook'], 'Convert to 9to5');
    if (!file) return;
    const parsed = path.parse(file);
    const output = path.join(parsed.dir, `${parsed.name}.9t5`);
    const channel = vscode.window.createOutputChannel('9to5');
    channel.show(true);
    channel.appendLine(`Converting ${file} to ${output}`);

    try {
      const executable = await cliPath(context);
      const result = await runCli(executable, ['convert', file, '--output', output], parsed.dir);
      if (result.stdout) channel.append(result.stdout);
      if (result.stderr) channel.append(result.stderr);
      const stat = await fs.promises.stat(output);
      if (!stat.isFile()) throw new Error('the output path is not a file');
      channel.appendLine(`Converted to ${output}`);
      vscode.window.showInformationMessage(`Converted to ${path.basename(output)}.`);
      await vscode.commands.executeCommand('vscode.open', vscode.Uri.file(output), { preview: true });
    } catch (error) {
      channel.appendLine(error.message);
      vscode.window.showErrorMessage(`Could not convert the source to 9to5: ${error.message}`);
    }
  });

  const showScheduleInfo = async (full = false) => {
    const file = await currentCalendar(
      ['.9t5', '.b', '.bf', '.ook', '.9t5c', '.png'],
      full ? 'Show Full Info' : 'Show Info',
    );
    if (!file) return;
    const channel = vscode.window.createOutputChannel('9to5 Info');
    channel.clear();
    channel.show(true);
    channel.appendLine(`${full ? 'Full info' : 'Info'} for ${file}`);

    try {
      const executable = await cliPath(context);
      const args = ['info', file];
      if (full) args.push('--full');
      const result = await runCli(executable, args, path.dirname(file));
      if (result.stdout) channel.append(result.stdout);
      if (result.stderr) channel.append(result.stderr);
    } catch (error) {
      channel.appendLine(error.message);
      vscode.window.showErrorMessage(`Could not read schedule info: ${error.message}`);
    }
  };
  const info = vscode.commands.registerCommand('9to5.infoSchedule', () => showScheduleInfo());
  const infoFull = vscode.commands.registerCommand('9to5.infoScheduleFull', () => showScheduleInfo(true));

  const unpack = vscode.commands.registerCommand('9to5.unpackCalendar', async () => {
    const activeUri = activeFileUri();
    const activeExtension = activeUri ? path.extname(activeUri.fsPath).toLowerCase() : '';
    let input = ['.9t5c', '.png'].includes(activeExtension) ? activeUri : undefined;
    if (!input) {
      const selected = await vscode.window.showOpenDialog({
        canSelectMany: false,
        canSelectFiles: true,
        canSelectFolders: false,
        openLabel: 'Unpack Calendar',
        filters: { '9to5 packages and calendar images': ['9t5c', 'png'] },
      });
      input = selected?.[0];
    }
    if (!input) return;

    const output = await vscode.window.showOpenDialog({
      canSelectMany: false,
      canSelectFiles: false,
      canSelectFolders: true,
      defaultUri: vscode.Uri.file(path.dirname(input.fsPath)),
      openLabel: 'Unpack Here',
    });
    if (!output?.[0]) return;

    const channel = vscode.window.createOutputChannel('9to5');
    channel.show(true);
    channel.appendLine(`Unpacking ${input.fsPath}`);
    try {
      const executable = await cliPath(context);
      const result = await runCli(
        executable,
        ['unpack', input.fsPath, '--output', output[0].fsPath],
        path.dirname(input.fsPath),
      );
      if (result.stdout) channel.append(result.stdout);
      if (result.stderr) channel.append(result.stderr);
      channel.appendLine(`Unpacked into ${output[0].fsPath}`);
      vscode.window.showInformationMessage(`Unpacked calendar into ${path.basename(output[0].fsPath)}.`);
    } catch (error) {
      channel.appendLine(error.message);
      vscode.window.showErrorMessage(`Could not unpack the calendar: ${error.message}`);
    }
  });

  const format = vscode.commands.registerCommand('9to5.formatSchedule', async () => {
    const editor = vscode.window.activeTextEditor;
    const file = await currentSchedule();
    if (!file || !editor) return;
    const version = editor.document.version;

    try {
      const executable = await cliPath(context);
      const formatted = await formatSource(context, executable, editor.document.getText(), file);
      if (editor.document.version !== version) {
        vscode.window.showWarningMessage('The schedule changed while formatting. Run Format Schedule again.');
        return;
      }
      const fullRange = new vscode.Range(
        editor.document.positionAt(0),
        editor.document.positionAt(editor.document.getText().length),
      );
      await editor.edit(edit => edit.replace(fullRange, formatted));
    } catch (error) {
      vscode.window.showErrorMessage(`Could not format the schedule: ${error.message}`);
    }
  });

  const updateCli = vscode.commands.registerCommand('9to5.updateCli', async () => {
    const configured = vscode.workspace.getConfiguration('9to5').get('cliPath', '').trim();
    if (configured) {
      vscode.window.showInformationMessage('A custom 9to5.cliPath is configured; update that CLI directly.');
      return;
    }
    try {
      const binary = path.join(context.globalStorageUri.fsPath, 'bin', binaryAsset('cli'));
      await fs.promises.rm(binary, { force: true });
      await cliPath(context);
      vscode.window.showInformationMessage('The 9to5 CLI is up to date.');
    } catch (error) {
      reportInstallError(error);
    }
  });

  context.subscriptions.push(sourceChanges, sourceFileSystem, packageSource, run, debug, debugConfiguration, debugAdapter, pack, packPng, convertBfTo9to5, info, infoFull, unpack, format, updateCli);
  startLanguageServer(context).catch(reportInstallError);
}

function deactivate() {}

module.exports = { activate, deactivate };
