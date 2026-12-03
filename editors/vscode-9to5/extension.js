const vscode = require('vscode');
const path = require('path');
const fs = require('fs');
const https = require('https');
const { spawn } = require('child_process');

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
  if (editor.document.languageId !== '9to5' || editor.document.isUntitled) {
    vscode.window.showErrorMessage('Save and open a .9t5 schedule first.');
    return undefined;
  }
  if (editor.document.isDirty && !(await editor.document.save())) return undefined;
  return editor.document.uri.fsPath;
}

function activeFileUri() {
  const editor = vscode.window.activeTextEditor;
  if (editor) return editor.document.uri;
  const input = vscode.window.tabGroups.activeTabGroup?.activeTab?.input;
  return input?.uri;
}

async function currentCalendar(extensions, promptLabel) {
  const activeUri = activeFileUri();
  const activeExtension = activeUri ? path.extname(activeUri.fsPath).toLowerCase() : '';
  if (activeUri && extensions.includes(activeExtension)) {
    const editor = vscode.window.activeTextEditor;
    if (activeExtension !== '.png' && editor?.document.isDirty && !(await editor.document.save())) return undefined;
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

function reportInstallError(error) {
  vscode.window.showErrorMessage(`Could not install or start 9to5: ${error.message}`);
}

function runCli(executable, args, cwd) {
  return new Promise((resolve, reject) => {
    const child = spawn(executable, args, { cwd, shell: false });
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
  const serverOptions = async () => ({
    command: await analyzerPath(context),
    args: [],
    options: { cwd: vscode.workspace.workspaceFolders?.[0]?.uri.fsPath },
  });
  const languageClient = new LanguageClient(
    '9to5-language-server',
    '9to5 Language Server',
    serverOptions,
    { documentSelector: [{ scheme: 'file', language: '9to5' }] },
  );
  context.subscriptions.push(languageClient);
  await languageClient.start();
}

function activate(context) {
  const run = vscode.commands.registerCommand('9to5.runSchedule', async () => {
    try {
      const file = await currentCalendar(['.9t5', '.b', '.bf', '.ook', '.9t5c', '.png'], 'Run Schedule');
      if (!file) return;
      const executable = await cliPath(context);

      const terminal = vscode.window.createTerminal({
        name: `9to5: ${path.basename(file)}`,
        cwd: path.dirname(file),
      });
      terminal.show();
      terminal.sendText(`${quote(executable)} run ${quote(file)}`);
    } catch (error) {
      reportInstallError(error);
    }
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
    const activeUri = vscode.window.activeTextEditor?.document.uri;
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

  context.subscriptions.push(run, pack, packPng, convertBfTo9to5, info, infoFull, unpack, format, updateCli);
  startLanguageServer(context).catch(reportInstallError);
}

function deactivate() {}

module.exports = { activate, deactivate };
