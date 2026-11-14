# MD Viewer — Markdown Direction

Adds RTL/LTR direction controls to VS Code's built-in Markdown preview.

Math supports `$...$`, `$$...$$`, `\(...\)`, and `\[...\]` using VS Code's bundled KaTeX renderer.

## Choose text direction

Open **Settings** (`Ctrl+,` on Windows/Linux or `Cmd+,` on macOS), search for `mdviewer.direction`, and choose a value under **MD Viewer: Direction**. Use the **User** tab for all projects or the **Workspace** tab for the current project.

- `auto` (default): detect direction separately for each text block.
- `rtl`: force right-to-left direction for text blocks.
- `ltr`: force left-to-right direction for text blocks.

For mixed Persian/Arabic and English text, start with `auto`: each text block uses its first strong directional character to determine its direction.

You can also set the direction in `settings.json`:

```json
"mdviewer.direction": "auto"
```

Replace `auto` with `rtl` or `ltr` to force a direction. Changes refresh the Markdown preview automatically; this setting controls the preview, not the Markdown source editor.

Code blocks and math formulas remain left-to-right. The extension sets Vazirmatn as the preview font and bundles it for offline use. You can override the font with VS Code's `markdown.preview.fontFamily` setting.

Open a Markdown preview with **Markdown: Open Preview** (`Ctrl+Shift+V` / `Cmd+Shift+V`).

## Package locally

From this directory, run `npx @vscode/vsce package` to create an installable `.vsix` file. Install it with `code --install-extension <file.vsix>`.

To publish it to the Visual Studio Marketplace, first create a Marketplace publisher whose ID matches the `publisher` field in `package.json`.
