//! Docs-drift guard: every `cncassets` top-level command and every
//! binary name must appear in the user-facing docs. `COMMANDS` below
//! mirrors the `COMMANDS` const in `crates/cli/src/main.rs` (single
//! source for completions/man); keep the two in sync when adding a
//! top-level command.

/// Top-level `cncassets` commands, mirroring `COMMANDS` in
/// `crates/cli/src/main.rs`.
const COMMANDS: &[&str] = &[
    "discover", "inspect", "mix", "map", "shp", "aud", "vqa", "wsa", "img", "pal", "tileset",
    "fnt", "batch", "mod", "meg", "help",
];

/// All shipped binary names.
const BINARIES: &[&str] = &[
    "cncassets",
    "cncdeps",
    "cncconvert",
    "cncviewer",
    "cncdepview",
];

fn read_doc(rel: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// True when `token` occurs in `text` delimited by non-identifier
/// characters (so `map` does not match inside `bitmap`).
fn contains_token(text: &str, token: &str) -> bool {
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut start = 0;
    while let Some(pos) = text[start..].find(token) {
        let i = start + pos;
        let before_ok = i == 0 || !is_ident(text[..i].chars().next_back().unwrap());
        let after = i + token.len();
        let after_ok = after >= text.len() || !is_ident(text[after..].chars().next().unwrap());
        if before_ok && after_ok {
            return true;
        }
        start = i + token.len();
    }
    false
}

#[test]
fn cncassets_commands_appear_in_readme_and_ux_ui() {
    let readme = read_doc("README.md");
    let ux_ui = read_doc("docs/UX_UI.md");
    for cmd in COMMANDS {
        assert!(
            contains_token(&readme, cmd),
            "README.md missing cncassets command token `{cmd}`"
        );
        assert!(
            contains_token(&ux_ui, cmd),
            "docs/UX_UI.md missing cncassets command token `{cmd}`"
        );
    }
}

#[test]
fn binary_names_appear_in_all_three_docs() {
    let docs = [
        ("README.md", read_doc("README.md")),
        ("docs/UX_UI.md", read_doc("docs/UX_UI.md")),
        ("AGENTS.md", read_doc("AGENTS.md")),
    ];
    for (name, text) in &docs {
        for bin in BINARIES {
            assert!(
                contains_token(text, bin),
                "{name} missing binary name `{bin}`"
            );
        }
    }
}
