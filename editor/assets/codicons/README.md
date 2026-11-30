# Codicons

The icons of the chrome of the editor are the glyphs of **Codicons**, the icon
font of Visual Studio Code.

- Source: <https://github.com/microsoft/vscode-codicons>
- Package: `@vscode/codicons` 0.0.46-24 (npm), file `dist/codicon.ttf`
- Font family name in the file: `codicon`
- Upem: 300, ascent: 300, descent: 0 — the glyph of an icon fills the em box,
  which is why an icon is drawn at `font-size = the size of its box`.

## Licenses

- The **icons** (the artwork in the font) are licensed under **CC BY 4.0**:
  see `LICENSE`. Attribution: *Codicons by Microsoft Corporation, licensed
  under CC BY 4.0.*
- The **code** of the project that builds the font is licensed under **MIT**:
  see `LICENSE-CODE`.

No file of the font is modified: `codicon.ttf` is the file the package ships.
The codepoints the editor uses are written down in
`editor/crates/platform/src/icons.rs`, next to the names of the icons, so that
the font can be updated without hunting for magic numbers.
