#!/usr/bin/env python3
"""Exercise the real CLI and stdio language server with isolated source files."""
import json
import os
import pathlib
import queue
import subprocess
import tempfile
import threading
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
VERUM = pathlib.Path(os.environ.get("VERUM", ROOT / "target/debug/verum"))


class Client:
    def __init__(self):
        self.proc = subprocess.Popen([VERUM, "lsp"], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        try:
            while True:
                headers = {}
                while True:
                    line = self.proc.stdout.readline()
                    if not line:
                        return
                    if line in (b"\r\n", b"\n"):
                        break
                    key, value = line.decode().split(":", 1)
                    headers[key.lower()] = value.strip()
                body = self.proc.stdout.read(int(headers["content-length"]))
                self.messages.put(json.loads(body))
        except Exception as error:
            self.messages.put(error)

    def send(self, message):
        body = json.dumps(dict(jsonrpc="2.0", **message), ensure_ascii=False).encode()
        self.proc.stdin.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        self.proc.stdin.flush()

    def request(self, method, params=None, error=False):
        self.next_id += 1
        ident = self.next_id
        self.send(dict(id=ident, method=method, params=params))
        while True:
            msg = self.messages.get(timeout=30)
            if isinstance(msg, Exception):
                raise msg
            if msg.get("id") == ident:
                if error:
                    assert "error" in msg, msg
                    return msg["error"]
                assert "error" not in msg, msg
                return msg["result"]

    def diagnostics(self):
        while True:
            msg = self.messages.get(timeout=30)
            if isinstance(msg, Exception):
                raise msg
            if msg.get("method") == "textDocument/publishDiagnostics":
                return msg["params"]

    def close(self):
        try:
            self.request("shutdown")
            self.send(dict(method="exit"))
            self.proc.wait(timeout=5)
        finally:
            if self.proc.poll() is None:
                self.proc.kill()
                self.proc.wait()
            self.proc.stdin.close()
            self.proc.stdout.close()
            self.proc.stderr.close()


class IdeTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name).resolve()
        self.client = Client()
        self.client.request("initialize", {})
        self.client.send(dict(method="initialized", params={}))

    def tearDown(self):
        self.client.close()
        self.tmp.cleanup()

    def open(self, path, text):
        self.client.send(dict(method="textDocument/didOpen", params={
            "textDocument": {"uri": path.as_uri(), "languageId": "verum",
                             "version": 1, "text": text}}))
        return self.client.diagnostics()["diagnostics"]

    def ask(self, path, method, line, column, **extra):
        return self.client.request("textDocument/" + method, {
            "textDocument": {"uri": path.as_uri()},
            "position": {"line": line, "character": column}, **extra})

    def test_navigation_rename_and_format(self):
        path = self.root / "main.vrm"
        text = '/// Double a value.\nfn twice(n: i32) -> i32 {\nreturn n+n;\n}\nfn main(){\nlet x=twice(3);\nprintln("🍎",x);\n}\n'
        self.assertEqual(self.open(path, text), [])
        self.assertIn("Double a value", self.ask(path, "hover", 5, 9)["contents"]["value"])
        definition = self.ask(path, "definition", 5, 9)
        self.assertEqual(definition["range"]["start"]["line"], 1)
        refs = self.ask(path, "references", 2, 7, context={"includeDeclaration": True})
        self.assertEqual(len(refs), 3)
        edits = self.ask(path, "rename", 2, 7, newName="value")["changes"][path.as_uri()]
        self.assertEqual(len(edits), 3)
        self.client.request("textDocument/rename", {
            "textDocument": {"uri": path.as_uri()}, "position": {"line": 2, "character": 7},
            "newName": "x"}, error=True)
        hints = self.client.request("textDocument/inlayHint", {
            "textDocument": {"uri": path.as_uri()},
            "range": {"start": {"line": 0, "character": 0},
                      "end": {"line": 9, "character": 0}}})
        self.assertTrue(any(h["label"] == ": i32" for h in hints))
        formatting = self.client.request("textDocument/formatting", {
            "textDocument": {"uri": path.as_uri()}, "options": {}})
        self.assertIn("    return n + n;", formatting[0]["newText"])
        path.write_text(text)
        self.assertEqual(subprocess.run([VERUM, "fmt", "--check", path],
                                        capture_output=True).returncode, 1)
        subprocess.run([VERUM, "fmt", path], check=True)
        subprocess.run([VERUM, "fmt", "--check", path], check=True)

    def test_diagnostics_and_counterexample(self):
        path = self.root / "main.vrm"
        errors = self.open(path, "fn main() { let x: i32 = true; }")
        self.assertEqual(errors[0]["code"], "E0210")
        text = (ROOT / "tests/contracts/fail/assertion.vrm").read_text()
        self.client.send(dict(method="textDocument/didChange", params={
            "textDocument": {"uri": path.as_uri(), "version": 2},
            "contentChanges": [{"text": text}]}))
        errors = self.client.diagnostics()["diagnostics"]
        self.assertTrue(any(d["code"] == "E0401" for d in errors), errors)
        models = self.client.request("verum/counterexamples", {
            "textDocument": {"uri": path.as_uri()}})
        self.assertTrue(models and models[0]["assignments"], models)

    def test_module_navigation_and_unsaved_overlay(self):
        path = self.root / "main.vrm"
        lib = self.root / "math.vrm"
        lib.write_text("fn twice(n: i32) -> i32 { return n * 2; }\n")
        text = "mod math;\nfn main() { println(math::twice(2)); }\n"
        self.assertEqual(self.open(path, text), [])
        definition = self.ask(path, "definition", 1, 27)
        self.assertEqual(definition["uri"], lib.as_uri())
        errors = self.open(lib, "fn twice(n: i32) -> i32 { return true; }\n")
        self.assertTrue(errors)
        # The root is rechecked using the unsaved module snapshot.
        result = self.ask(path, "definition", 1, 27)
        self.assertIsNone(result)
        self.assertIn("return n * 2", lib.read_text())

    def test_package_analysis_does_not_write_lock(self):
        (self.root / "Verum.toml").write_text(
            '[package]\nname = "math"\nversion = "0.1.0"\nedition = "2026"\n')
        (self.root / "lib.vrm").write_text("fn twice(n: i32) -> i32 { return n * 2; }\n")
        path = self.root / "main.vrm"
        self.assertEqual(self.open(path, "fn main() { println(math::twice(2)); }"), [])
        self.assertFalse((self.root / "Verum.lock").exists())

    def test_completion_during_incomplete_edit(self):
        path = self.root / "main.vrm"
        self.assertTrue(self.open(path, "fn helper() {}\nfn main() { let "))
        result = self.ask(path, "completion", 1, 16)
        self.assertIn("helper", [item["label"] for item in result["items"]])

    def test_rename_refuses_untracked_specification(self):
        path = self.root / "main.vrm"
        text = "fn f(x: u8) -> u8 ensures result == x { return x; }\n"
        self.assertEqual(self.open(path, text), [])
        self.client.request("textDocument/rename", {
            "textDocument": {"uri": path.as_uri()}, "position": {"line": 0, "character": 5},
            "newName": "value"}, error=True)


if __name__ == "__main__":
    unittest.main(verbosity=2)
