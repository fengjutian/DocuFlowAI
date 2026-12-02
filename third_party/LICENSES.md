# Third-party licenses

- Rust regex 1.13.1 — MIT or Apache-2.0. The pinned crate archive includes both license texts.
- Rust zip 9.9.0 — MIT. The pinned crate archive includes the license text.
- Rust flate2 1.1.11 — MIT or Apache-2.0. The pinned crate archive includes both license texts.
- Rust zlib-rs 0.6.8 — Zlib. The pinned crate archive includes the license text. This is the compression library behind the reading of a compressed zip package; it is pure Rust, so no C library is built.
- Rust crc32fast 1.5.6 — MIT or Apache-2.0. The pinned crate archive includes both license texts.
- Rust constant_time_eq 0.6.2 — CC0-1.0 or MIT-0 or Apache-2.0. The pinned crate archive includes the license texts.
- Rust nix 0.32.0 — MIT. The pinned crate archive includes the license text.
- Rust typed-path 0.13.0 — MIT or Apache-2.0. The pinned crate archive includes both license texts.
- Rust zeroize 1.9.2 and zeroize_derive 1.5.0 — Apache-2.0 or MIT. The pinned crate archives include both license texts.
- Codicons 0.0.46-24 (the icon font of the editor's chrome) — the icons are licensed under CC BY 4.0, the code that builds the font under MIT. Attribution: *Codicons by Microsoft Corporation, licensed under CC BY 4.0.* License texts live in `editor/assets/codicons/` (`LICENSE`, `LICENSE-CODE`), and the font is shipped unmodified from the npm package `@vscode/codicons`.

## The npm packages of this repository

These are the runtime dependencies of the agent runtime (`codeweaver-hermes-lab`) and the console
(`codeweaver-workspace`). Build tools are not listed: they do not ship. The versions are the ones
the lock files resolve, and `scripts/check-third-party.py` (run by CI) checks that the list still
matches the lock files. The packages these pull in transitively keep the license their own package
declares.

- npm `@earendil-works/pi-agent-core` 1.5.0 — MIT. The agent harness the runtime embeds.
- npm `@earendil-works/pi-ai` 1.5.0 — MIT. The model client the agent harness talks to.
- npm `jsonc-parser` 3.3.1 — MIT. Reads Zed's settings, which are JSON with comments.
- npm `@tailwindcss/vite` 4.3.5 — MIT. The Tailwind plugin the console's build uses.
- npm `@tauri-apps/api` 2.11.1 — Apache-2.0 OR MIT. The bridge to the desktop shell.
- npm `@tauri-apps/plugin-opener` 2.5.0 — MIT OR Apache-2.0. Opens external links from the console.
- npm `class-variance-authority` 0.7.1 — Apache-2.0. Variant handling for the console's components.
- npm `clsx` 2.1.1 — MIT. Conditional class names.
- npm `cn` 0.5.2 — MIT. The console's class name helper.
- npm `lucide-react` 1.70.0 — ISC. The icon set; every icon is named by meaning, no emoji.
- npm `next-themes` 0.4.6 — MIT. The console's light/dark switch.
- npm `radix-ui` 1.8.1 — MIT. The unstyled primitives behind the shadcn/ui components.
- npm `react` 19.3.1 — MIT. The console's UI runtime.
- npm `react-dom` 19.3.1 — MIT. The DOM renderer for React.
- npm `react-router-dom` 7.18.5 — MIT. The console's routing.
- npm `sonner` 2.0.8 — MIT. The toast notifications.
- npm `tailwind-merge` 3.7.0 — MIT. Merges Tailwind classes without conflicts.
- npm `tailwindcss` 4.3.5 — MIT. The styling system.
- npm `zustand` 5.1.0 — MIT. Holds the console's connection settings.
