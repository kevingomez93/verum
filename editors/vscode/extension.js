'use strict';
const vscode = require('vscode');
const { spawn } = require('node:child_process');
const { Decoder, encode } = require('./protocol');

let client;

class Client {
  constructor(output) {
    this.output = output;
    this.pending = new Map();
    this.next = 1;
    const executable = vscode.workspace.getConfiguration('verum').get('executablePath', 'verum');
    const cwd = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    this.proc = spawn(executable, ['lsp'], { cwd, stdio: ['pipe', 'pipe', 'pipe'] });
    const decoder = new Decoder();
    this.proc.stdout.on('data', data => {
      try {
        for (const m of decoder.push(data)) {
          if (m.method === 'textDocument/publishDiagnostics') {
            this.onDiagnostics?.(m.params);
          } else if (m.id !== undefined && this.pending.has(m.id)) {
            const { resolve, reject, timer } = this.pending.get(m.id);
            clearTimeout(timer);
            this.pending.delete(m.id);
            if (m.error) reject(new Error(m.error.message)); else resolve(m.result);
          }
        }
      } catch (e) { this.fail(e); this.proc.kill(); }
    });
    this.proc.stderr.on('data', data => output.append(data.toString()));
    this.proc.on('error', e => this.fail(e));
    this.proc.stdin.on('error', e => this.fail(e));
    this.proc.on('exit', (code, signal) => this.fail(new Error('Verum server exited: ' + (signal || code))));
  }
  fail(error) {
    this.output.appendLine(String(error));
    for (const { reject, timer } of this.pending.values()) {
      clearTimeout(timer);
      reject(error);
    }
    this.pending.clear();
  }
  notify(method, params) {
    if (this.proc.stdin.writable) this.proc.stdin.write(encode({ jsonrpc: '2.0', method, params }));
  }
  request(method, params) {
    return new Promise((resolve, reject) => {
      const id = this.next++;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error('Verum server request timed out'));
      }, 120000);
      this.pending.set(id, { resolve, reject, timer });
      if (!this.proc.stdin.writable) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(new Error('Verum server is not running'));
      } else {
        this.proc.stdin.write(encode({ jsonrpc: '2.0', id, method, params }));
      }
    });
  }
  async stop() {
    try { await this.request('shutdown', null); } catch (_) {}
    this.notify('exit', null);
    this.proc.kill();
  }
}

const selector = [{ language: 'verum', scheme: 'file' }];
const isVerum = d => d.languageId === 'verum' && d.uri.scheme === 'file';
const doc = d => ({ uri: d.uri.toString() });
const pos = p => ({ line: p.line, character: p.character });
const range = r => new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
const loc = l => new vscode.Location(vscode.Uri.parse(l.uri), range(l.range));
const edit = e => new vscode.TextEdit(range(e.range), e.newText);

async function activate(context) {
  const output = vscode.window.createOutputChannel('Verum');
  const diagnostics = vscode.languages.createDiagnosticCollection('verum');
  const models = new Map();
  context.subscriptions.push(output, diagnostics);
  try {
    client = new Client(output);
    client.onDiagnostics = p => {
      const uri = vscode.Uri.parse(p.uri);
      models.set(p.uri, p.diagnostics.filter(d => d.data?.counterexample).map(d => d.data.counterexample));
      diagnostics.set(uri, p.diagnostics.map(d => {
        const result = new vscode.Diagnostic(range(d.range), d.message, vscode.DiagnosticSeverity.Error);
        result.code = d.code;
        result.source = 'verum';
        return result;
      }));
    };
    await client.request('initialize', { processId: process.pid, capabilities: {} });
    client.notify('initialized', {});
    const open = d => {
      if (isVerum(d)) client.notify('textDocument/didOpen', {
        textDocument: { ...doc(d), languageId: 'verum', version: d.version, text: d.getText() }
      });
    };
    context.subscriptions.push(
      vscode.workspace.onDidOpenTextDocument(open),
      vscode.workspace.onDidChangeTextDocument(e => {
        if (isVerum(e.document)) client.notify('textDocument/didChange', {
          textDocument: { ...doc(e.document), version: e.document.version },
          contentChanges: [{ text: e.document.getText() }]
        });
      }),
      vscode.workspace.onDidCloseTextDocument(d => {
        if (isVerum(d)) {
          client.notify('textDocument/didClose', { textDocument: doc(d) });
          diagnostics.delete(d.uri);
          models.delete(d.uri.toString());
        }
      }),
      vscode.languages.registerDocumentFormattingEditProvider(selector, {
        async provideDocumentFormattingEdits(d) {
          return (await client.request('textDocument/formatting', { textDocument: doc(d), options: {} })).map(edit);
        }
      }),
      vscode.languages.registerCompletionItemProvider(selector, {
        async provideCompletionItems(d, p) {
          const result = await client.request('textDocument/completion', { textDocument: doc(d), position: pos(p) });
          return result.items.map(i => {
            const kind = i.kind === 3 ? vscode.CompletionItemKind.Function :
              i.kind === 6 ? vscode.CompletionItemKind.Variable : vscode.CompletionItemKind.Keyword;
            const item = new vscode.CompletionItem(i.label, kind);
            item.detail = i.detail;
            return item;
          });
        }
      }, '.'),
      vscode.languages.registerHoverProvider(selector, {
        async provideHover(d, p) {
          const result = await client.request('textDocument/hover', { textDocument: doc(d), position: pos(p) });
          return result ? new vscode.Hover(new vscode.MarkdownString(result.contents.value)) : undefined;
        }
      }),
      vscode.languages.registerDefinitionProvider(selector, {
        async provideDefinition(d, p) {
          const result = await client.request('textDocument/definition', { textDocument: doc(d), position: pos(p) });
          return result ? loc(result) : undefined;
        }
      }),
      vscode.languages.registerReferenceProvider(selector, {
        async provideReferences(d, p, context) {
          return (await client.request('textDocument/references', {
            textDocument: doc(d), position: pos(p), context: { includeDeclaration: context.includeDeclaration }
          })).map(loc);
        }
      }),
      vscode.languages.registerRenameProvider(selector, {
        async prepareRename(d, p) {
          const result = await client.request('textDocument/prepareRename', { textDocument: doc(d), position: pos(p) });
          if (!result) throw new Error('This symbol cannot be safely renamed');
          return { range: range(result.range), placeholder: result.placeholder };
        },
        async provideRenameEdits(d, p, newName) {
          const result = await client.request('textDocument/rename', {
            textDocument: doc(d), position: pos(p), newName
          });
          const edits = new vscode.WorkspaceEdit();
          for (const [uri, changes] of Object.entries(result.changes)) {
            edits.set(vscode.Uri.parse(uri), changes.map(edit));
          }
          return edits;
        }
      }),
      vscode.languages.registerInlayHintsProvider(selector, {
        async provideInlayHints(d, r) {
          const result = await client.request('textDocument/inlayHint', {
            textDocument: doc(d), range: { start: pos(r.start), end: pos(r.end) }
          });
          return result.map(i => new vscode.InlayHint(
            new vscode.Position(i.position.line, i.position.character), i.label, vscode.InlayHintKind.Type
          ));
        }
      }),
      vscode.commands.registerCommand('verum.counterexamples', async () => {
        const d = vscode.window.activeTextEditor?.document;
        if (!d || !isVerum(d)) return;
        const entries = await client.request('verum/counterexamples', { textDocument: doc(d) });
        if (!entries.length) {
          vscode.window.showInformationMessage('No verification counterexamples for this document.');
          return;
        }
        const panel = vscode.window.createWebviewPanel(
          'verumCounterexamples', 'Verum Counterexamples', vscode.ViewColumn.Beside, {}
        );
        const escape = value => String(value).replace(/[&<>"']/g, ch => ({
          '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'
        })[ch]);
        const tables = entries.map(e => '<h2>' + escape(e.code) + '</h2><p>' +
          escape(e.message) + '</p><table><tr><th>Variable</th><th>Value</th></tr>' +
          e.assignments.map(a => '<tr><td>' + escape(a.name) + '</td><td>' +
            escape(a.value) + '</td></tr>').join('') + '</table>').join('');
        panel.webview.html = '<!DOCTYPE html><html><head><meta charset="utf-8">' +
          '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'">' +
          '</head><body><h1>Verification counterexamples</h1>' +
          '<p>Abstract counterexamples may describe states admitted by an incomplete contract or invariant.</p>' +
          tables + '</body></html>';
      })
    );
    vscode.workspace.textDocuments.forEach(open);
  } catch (e) {
    output.appendLine(String(e));
    vscode.window.showErrorMessage('Could not start Verum. Check verum.executablePath and the Verum output channel.');
  }
}

async function deactivate() {
  if (client) await client.stop();
}
module.exports = { activate, deactivate };
