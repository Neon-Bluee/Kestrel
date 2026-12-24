# Kestrel

A fast, zero-bloat desktop file explorer built with Rust and Tauri 2.

## Features
- Browser-style tabs and split-pane view
- Parallel fuzzy search powered by `ignore` and `nucleo-matcher`
- Instant text, code, image, and PDF previews
- Live folder watching with `notify`
- Keyboard shortcuts: `Cmd/Ctrl+K` (Search), `Space` (Preview), `Cmd/Ctrl+\` (Split), `Cmd/Ctrl+T` (New Tab), `Cmd/Ctrl+.` (Hidden Files)

## Build from Source

    cargo install tauri-cli --version "^2" --locked
    cargo tauri dev
