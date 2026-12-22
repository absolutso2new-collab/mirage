import argparse
import pathlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent

AST_HOOKS_SCRIPT = r"""
const fs = require("fs");
const path = require("path");
const ts = require("./apps/tg-ui/node_modules/typescript");

function walk(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (p.endsWith(".tsx") || p.endsWith(".ts")) out.push(p);
  }
  return out;
}

const HOOK_RE = /^use[A-Z]/;

function isHookCall(node) {
  if (!ts.isCallExpression(node)) return false;
  let name = "";
  if (ts.isIdentifier(node.expression)) name = node.expression.text;
  else if (ts.isPropertyAccessExpression(node.expression)) name = node.expression.name.text;
  return HOOK_RE.test(name);
}

function hasDirectReturn(node) {
  let found = false;
  function walkR(n) {
    if (found || ts.isFunctionLike(n)) return;
    if (ts.isReturnStatement(n)) { found = true; return; }
    ts.forEachChild(n, walkR);
  }
  walkR(node);
  return found;
}

const violations = [];

function checkFunctionBody(sf, file, fnName, block) {
  if (!block || !ts.isBlock(block)) return;
  let seenReturnLine = null;
  function scanCond(node, inCond) {
    if (ts.isFunctionLike(node) || ts.isClassLike(node)) return;
    if (isHookCall(node) && inCond) {
      const lc = sf.getLineAndCharacterOfPosition(node.getStart());
      violations.push(`CONDITIONAL HOOK: ${file}:${lc.line + 1} in ${fnName}: ${node.getText(sf).slice(0, 70)}`);
    }
    const nextCond =
      inCond ||
      ts.isIfStatement(node) ||
      ts.isConditionalExpression(node) ||
      ts.isSwitchStatement(node) ||
      ts.isForStatement(node) ||
      ts.isForOfStatement(node) ||
      ts.isForInStatement(node) ||
      ts.isWhileStatement(node) ||
      (ts.isBinaryExpression(node) &&
        (node.operatorToken.kind === ts.SyntaxKind.AmpersandAmpersandToken ||
         node.operatorToken.kind === ts.SyntaxKind.BarBarToken));
    ts.forEachChild(node, (c) => scanCond(c, nextCond));
  }
  for (const stmt of block.statements) {
    if (seenReturnLine !== null) {
      function findHooksAfterReturn(node) {
        if (ts.isFunctionLike(node) || ts.isClassLike(node)) return;
        if (isHookCall(node)) {
          const lc = sf.getLineAndCharacterOfPosition(node.getStart());
          violations.push(`HOOK AFTER RETURN (L${seenReturnLine}): ${file}:${lc.line + 1} in ${fnName}: ${node.getText(sf).slice(0, 70)}`);
        }
        ts.forEachChild(node, findHooksAfterReturn);
      }
      findHooksAfterReturn(stmt);
    }
    scanCond(stmt, false);
    if (ts.isReturnStatement(stmt) || (ts.isIfStatement(stmt) && hasDirectReturn(stmt))) {
      if (seenReturnLine === null) {
        seenReturnLine = sf.getLineAndCharacterOfPosition(stmt.getStart()).line + 1;
      }
    }
  }
}

for (const file of walk("apps/tg-ui/src")) {
  const src = fs.readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, src, ts.ScriptTarget.Latest, true);
  function visit(node) {
    if (ts.isFunctionDeclaration(node) && node.name && (/^[A-Z]/.test(node.name.text) || HOOK_RE.test(node.name.text))) {
      checkFunctionBody(sf, file, node.name.text, node.body);
    } else if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && (/^[A-Z]/.test(node.name.text) || HOOK_RE.test(node.name.text)) && node.initializer) {
      let init = node.initializer;
      if (ts.isCallExpression(init) && init.arguments.length > 0 && ts.isFunctionLike(init.arguments[0])) {
        init = init.arguments[0];
      }
      if (ts.isFunctionLike(init)) checkFunctionBody(sf, file, node.name.text, init.body);
    }
    ts.forEachChild(node, visit);
  }
  visit(sf);
}

if (violations.length > 0) {
  console.error(violations.join("\n"));
  process.exit(1);
}
console.log("AST Rules-of-Hooks audit: 0 violations");
"""


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def resolve_cmd(cmd: list[str]) -> list[str]:
    exe = shutil.which(cmd[0])
    if not exe and sys.platform == "win32":
        for ext in (".cmd", ".exe", ".bat"):
            cand = shutil.which(f"{cmd[0]}{ext}")
            if cand:
                exe = cand
                break
    return [exe or cmd[0], *cmd[1:]]


def run_cmd(cmd: list[str], cwd: pathlib.Path | None = None) -> tuple[int, str]:
    res = subprocess.run(
        resolve_cmd(cmd),
        cwd=str(cwd or ROOT),
        shell=False,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return res.returncode, res.stdout


def static_checks() -> list[str]:
    errors: list[str] = []

    def check(cond: bool, msg: str) -> None:
        if not cond:
            errors.append(msg)

    # 1. AST audit for React Rules of Hooks (fixes React Error #310)
    node_exe = shutil.which("node") or "node"
    res = subprocess.run(
        [node_exe, "-e", AST_HOOKS_SCRIPT],
        cwd=str(ROOT),
        shell=False,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if res.returncode != 0:
        errors.append(f"React Rules-of-Hooks AST audit failed:\n{res.stdout.strip()}")

    top_player = read_text("apps/tg-ui/src/components/TopMusicPlayer.tsx")
    picker = read_text("apps/tg-ui/src/components/StickerGifPicker.tsx")
    sticker_player = read_text("apps/tg-ui/src/components/StickerPlayer.tsx")
    media_cache = read_text("apps/tg-ui/src/api/mediaCache.ts")
    tauri_lib = read_text("apps/tg-ui/src-tauri/src/lib.rs")
    css = read_text("apps/tg-ui/src/styles/iosLiquidGlass.css")

    check(
        top_player.index("progressRectRef") < top_player.index("if (!track) return null;"),
        "TopMusicPlayer.tsx must declare progressRectRef before early return null",
    )
    check(
        picker.index("handleCustomEmojiClick") < picker.index("if (!isOpen) return null;"),
        "StickerGifPicker.tsx must declare handleCustomEmojiClick before early return null",
    )

    # 2. WebView2 RAM & Lottie teardown checks
    check(
        "teardownAnim" in sticker_player and "c.width = 0" in sticker_player and "c.height = 0" in sticker_player,
        "StickerPlayer.tsx must destroy offscreen Lottie instances and zero canvas dimensions",
    )
    check("MAX_CACHE_ENTRIES = 10" in sticker_player, "StickerPlayer.tsx must cap MAX_CACHE_ENTRIES = 10")
    check("MAX_OBJECT_URLS = 48" in media_cache, "mediaCache.ts must cap MAX_OBJECT_URLS = 48")
    check(
        "--lite-mode" in tauri_lib
        and "TranslateUI" in tauri_lib
        and '"stories"' in tauri_lib
        and '"album_art"' in tauri_lib,
        "src-tauri/src/lib.rs missing --lite-mode, TranslateUI, or stories/album_art cache buckets",
    )

    # 3. CSS invariants preserved
    check(css.count("backdrop-filter:") == 0, "CSS invariant failed: backdrop-filter found")
    check(css.count("content-visibility:") == 0, "CSS invariant failed: content-visibility found")
    check(css.count("transition: all") == 0, "CSS invariant failed: transition: all found")

    # 4. Clean portable release package check
    zip_path = ROOT / "dist_release" / "Mirage_Portable.zip"
    if zip_path.exists():
        with zipfile.ZipFile(zip_path, "r") as zf:
            names = [n.replace("\\", "/") for n in zf.namelist()]
            for required in (
                "Mirage/Mirage.exe",
                "Mirage/tg-daemon.exe",
                "Mirage/.env.example",
                "Mirage/README.md",
                "Mirage/LICENSE",
            ):
                check(required in names, f"Mirage_Portable.zip missing {required}")
            for n in names:
                low = n.lower()
                if (
                    low.endswith("/.env")
                    or "/data/" in low
                    or low.endswith(".db")
                    or low.endswith(".session")
                    or low.endswith(".log")
                ):
                    errors.append(f"Dirty private file found in Mirage_Portable.zip: {n}")

    return errors


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    errors = static_checks()

    if not args.skip_build:
        checks = [
            ("npm run build", ["npm", "--prefix", "apps/tg-ui", "run", "build"]),
            (
                "cargo clippy workspace",
                ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
            ),
            (
                "cargo clippy src-tauri",
                [
                    "cargo",
                    "clippy",
                    "--manifest-path",
                    "apps/tg-ui/src-tauri/Cargo.toml",
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings",
                ],
            ),
            ("cargo test workspace", ["cargo", "test", "--workspace"]),
            (
                "cargo test src-tauri",
                [
                    "cargo",
                    "test",
                    "--manifest-path",
                    "apps/tg-ui/src-tauri/Cargo.toml",
                    "--lib",
                ],
            ),
        ]
        for label, cmd in checks:
            print(f"[VERIFY] Running {label}...")
            rc, out = run_cmd(cmd)
            if rc != 0:
                errors.append(f"{label} failed (exit {rc}):\n{out[-2000:]}")
            else:
                print(f"[VERIFY] {label}: OK")

    if errors:
        print("\nSTEP 40 VERIFICATION: FAIL")
        for err in errors:
            print(" -", err)
        sys.exit(1)

    print("\nSTEP 40 VERIFICATION: PASS")


if __name__ == "__main__":
    main()
