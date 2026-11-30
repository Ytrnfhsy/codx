//! The wire's fingerprint: fails when what goes over the network changed and
//! `PROTOCOL_VERSION` did not (a client and a server of different builds would then
//! misread each other instead of being turned away).
//!
//! The fingerprint covers every type `shared` serializes (`#[derive(.. Serialize ..)]`:
//! the messages and everything inside them, in the order of their fields and variants)
//! and the packet layer (`net.rs`), comments and spacing left out. `protocol.lock` keeps
//! it with the version it belongs to.
//!
//! After a change to the wire: bump `PROTOCOL_VERSION` (consts.rs), then write the new
//! fingerprint down:
//!
//!   UPDATE_PROTOCOL_LOCK=1 cargo test -p toon_shared --test protocol_lock
//!
//! (A change that only looks like one — a renamed field with the same type and place, a
//! type that never goes over the network — still needs the lock rewritten, by hand
//! judgement: then the version may stay.)

use sha2::{Digest, Sha256};
use std::path::Path;
use toon_shared::consts::PROTOCOL_VERSION;

const LOCK: &str = "protocol.lock";

/// Source without comments and without any whitespace (formatting changes nothing).
fn squeeze(src: &str) -> String {
    let mut out = String::new();
    let mut chars = src.chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            // a char literal ('"', '\''…), not a lifetime ('a)
            '\'' => {
                out.push(c);
                let mut ahead = chars.clone();
                let lit = match (ahead.next(), ahead.next(), ahead.next()) {
                    (Some('\\'), Some(_), _) => true,
                    (Some(_), Some('\''), _) => true,
                    _ => false,
                };
                if lit {
                    // up to the closing quote
                    let mut esc = false;
                    for c in chars.by_ref() {
                        out.push(c);
                        if !esc && c == '\'' {
                            break;
                        }
                        esc = !esc && c == '\\';
                    }
                }
            }
            '"' => {
                in_str = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out
}

/// Every item of `src` (squeezed) derived with `Serialize`: its attributes and its
/// definition up to the closing brace (or semicolon).
fn serialized_items(src: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find("#[derive(") {
        let after = &rest[i..];
        let end_attr = after.find(")]").map_or(after.len(), |e| e + 2);
        if !after[..end_attr].contains("Serialize") {
            rest = &after[end_attr..];
            continue;
        }
        // to the end of the item: the brace that closes the first opened one, or a `;`
        // before any brace (a tuple or unit struct)
        let mut depth = 0i32;
        let mut end = after.len();
        for (k, c) in after.char_indices().skip(end_attr) {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = k + 1;
                        break;
                    }
                }
                ';' if depth == 0 => {
                    end = k + 1;
                    break;
                }
                _ => {}
            }
        }
        items.push(after[..end].to_string());
        rest = &after[end..];
    }
    items
}

fn fingerprint() -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    let mut parts = Vec::new();
    for f in files {
        let src = squeeze(&std::fs::read_to_string(&f).unwrap());
        if f.file_name().is_some_and(|n| n == "net.rs") {
            // the packet layer as a whole: headers, acks, splitting
            parts.push(src);
        } else {
            parts.extend(serialized_items(&src));
        }
    }
    // (where a type lives does not matter, only what it is)
    parts.sort();
    let mut h = Sha256::new();
    for p in &parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

#[test]
fn the_wire_changes_only_with_the_protocol_version() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(LOCK);
    let now = format!(
        "version {PROTOCOL_VERSION}\nfingerprint {}\n",
        fingerprint()
    );
    if std::env::var_os("UPDATE_PROTOCOL_LOCK").is_some() {
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let locked = std::fs::read_to_string(&path).unwrap_or_default();
    let field = |text: &str, key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key).map(|v| v.trim().to_string()))
            .unwrap_or_default()
    };
    let (was_v, was_f) = (field(&locked, "version "), field(&locked, "fingerprint "));
    let (now_v, now_f) = (field(&now, "version "), field(&now, "fingerprint "));
    assert!(
        was_f == now_f || was_v != now_v,
        "what goes over the network changed, but PROTOCOL_VERSION is still {now_v}: bump it \
         in crates/shared/src/consts.rs, then rewrite the lock with\n  \
         UPDATE_PROTOCOL_LOCK=1 cargo test -p toon_shared --test protocol_lock"
    );
    assert!(
        was_f == now_f && was_v == now_v,
        "PROTOCOL_VERSION is {now_v} (the lock says {was_v}): write the new fingerprint \
         down with\n  UPDATE_PROTOCOL_LOCK=1 cargo test -p toon_shared --test protocol_lock"
    );
}

#[test]
fn the_fingerprint_ignores_comments_and_spacing() {
    let a = "/// doc\n#[derive(Serialize)]\npub enum A {\n    X, // one\n    Y(u8),\n}\nfn f() {}";
    let b = "#[derive(Serialize)] pub enum A { X, /* one */ Y(u8), }\nfn g() { 1 }";
    assert_eq!(serialized_items(&squeeze(a)), serialized_items(&squeeze(b)));
    // the order of variants is the wire
    let c = "#[derive(Serialize)] pub enum A { Y(u8), X }";
    assert_ne!(serialized_items(&squeeze(a)), serialized_items(&squeeze(c)));
    // a tuple struct ends at its semicolon; not serialized: not counted
    let d = "#[derive(Serialize)] pub struct B(u8);\n#[derive(Clone)] struct C { x: u8 }";
    assert_eq!(
        serialized_items(&squeeze(d)),
        vec!["#[derive(Serialize)]pubstructB(u8);"]
    );
}
