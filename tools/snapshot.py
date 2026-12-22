import os
import sys
from pathlib import Path

def generate_snapshot():
    root = Path(__file__).resolve().parent.parent
    ignore_dirs = {
        ".git",
        "target",
        "node_modules",
        "references",
        "dist",
        "dist_release",
        "data",
        "my_icons",
        "assets_raw",
        "__pycache__",
        ".venv",
        "venv",
    }
    ignore_files = {
        ".env",
        "accounts.json",
        "mirage_ipc.json",
        "mirage.lock",
    }
    ignore_suffixes = (
        ".db",
        ".db-wal",
        ".db-shm",
        ".session",
        ".dpapi",
        ".log",
    )

    def should_ignore(entry: Path) -> bool:
        name = entry.name.lower()
        if entry.is_dir():
            return name in ignore_dirs
        if name in ignore_files:
            return True
        if name.startswith(".env.") and name != ".env.example":
            return True
        if name.startswith("accounts.json.") or name.startswith("credentials.dpapi"):
            return True
        return name.endswith(ignore_suffixes)
    
    # 1. Build directory tree
    tree_lines = []
    
    def walk_tree(dir_path: Path, prefix: str = ""):
        try:
            entries = sorted(list(dir_path.iterdir()), key=lambda p: (p.is_file(), p.name.lower()))
        except Exception:
            return
        
        filtered = [e for e in entries if not should_ignore(e)]
        for idx, entry in enumerate(filtered):
            is_last = (idx == len(filtered) - 1)
            connector = "└── " if is_last else "├── "
            tree_lines.append(f"{prefix}{connector}{entry.name}")
            if entry.is_dir():
                next_prefix = prefix + ("    " if is_last else "│   ")
                walk_tree(entry, next_prefix)

    tree_lines.append(f"{root.name}/")
    walk_tree(root)
    tree_text = "\n".join(tree_lines)
    
    # 2. Collect Cargo.toml files
    cargo_sections = []
    cargo_files = [root / "Cargo.toml"]
    crates_dir = root / "crates"
    if crates_dir.is_dir():
        for crate_dir in sorted(crates_dir.iterdir()):
            if crate_dir.is_dir():
                c_toml = crate_dir / "Cargo.toml"
                if c_toml.is_file():
                    cargo_files.append(c_toml)
    
    # Also include apps Cargo.toml files (such as apps/tg-ui/src-tauri/Cargo.toml)
    apps_dir = root / "apps"
    if apps_dir.is_dir():
        for c_toml in sorted(apps_dir.rglob("Cargo.toml")):
            if c_toml.is_file() and not any(part in ignore_dirs for part in c_toml.parts):
                cargo_files.append(c_toml)
                    
    for c_file in cargo_files:
        if c_file.is_file():
            rel_path = c_file.relative_to(root).as_posix()
            content = c_file.read_text(encoding="utf-8")
            cargo_sections.append(f"### `{rel_path}`\n```toml\n{content}\n```")
            
    cargo_text = "\n\n".join(cargo_sections)
    
    # 3. Read PROJECT_STATE.md
    state_file = root / "PROJECT_STATE.md"
    if state_file.is_file():
        state_text = state_file.read_text(encoding="utf-8")
    else:
        state_text = "PROJECT_STATE.md not found."

    # 4. Scan all .rs files in crates/ and apps/ for pub declarations
    pub_lines = []
    rs_dirs = [crates_dir, apps_dir]
    for scan_dir in rs_dirs:
        if scan_dir.is_dir():
            for rs_file in sorted(scan_dir.rglob("*.rs")):
                if any(part in ignore_dirs for part in rs_file.parts):
                    continue
                rel_path = rs_file.relative_to(root).as_posix()
                try:
                    lines = rs_file.read_text(encoding="utf-8").splitlines()
                except Exception:
                    continue
                file_pub = [line.strip() for line in lines if line.strip().startswith("pub ")]
                if file_pub:
                    pub_lines.append(f"### `{rel_path}`")
                    for pl in file_pub:
                        pub_lines.append(f"- `{pl}`")
                    pub_lines.append("")
                
    pub_text = "\n".join(pub_lines) if pub_lines else "No pub items found."
    
    # 5. Assemble snapshot content
    snapshot_content = f"""# PROJECT SNAPSHOT

## 1. Directory Tree
```
{tree_text}
```

## 2. Cargo.toml Configurations
{cargo_text}

## 3. PROJECT_STATE.md
{state_text}

## 4. Public Rust Contracts
{pub_text}
"""

    docs_dir = root / "docs"
    docs_dir.mkdir(parents=True, exist_ok=True)
    snapshot_file = docs_dir / "PROJECT_SNAPSHOT.md"
    snapshot_file.write_text(snapshot_content, encoding="utf-8")
    
    line_count = len(snapshot_content.splitlines())
    char_count = len(snapshot_content)
    print(f"[OK] Snapshot created: {snapshot_file} ({line_count} lines, {char_count} chars)")

if __name__ == "__main__":
    generate_snapshot()
