const vscode = require('vscode');

const directions = new Set(['auto', 'rtl', 'ltr']);

function findClosingDelimiter(source, delimiter, from) {
  for (let index = source.indexOf(delimiter, from); index !== -1; index = source.indexOf(delimiter, index + delimiter.length)) {
    let slashes = 0;
    for (let i = index - 1; i >= 0 && source[i] === '\\'; i--) slashes++;
    if (slashes % 2 === 0) return index;
  }
  return -1;
}

function activate(context) {
  context.subscriptions.push(vscode.workspace.onDidChangeConfiguration(event => {
    if (event.affectsConfiguration('mdviewer.direction')) {
      vscode.commands.executeCommand('markdown.preview.refresh').then(undefined, () => {});
    }
  }));

  return {
    extendMarkdownIt(md) {
      md.inline.ruler.before('escape', 'mdviewer_math_inline', (state, silent) => {
        if (state.src.slice(state.pos, state.pos + 2) !== '\\(') return false;
        const start = state.pos + 2;
        const end = findClosingDelimiter(state.src, '\\)', start);
        if (end < start || !state.src.slice(start, end).trim()) return false;
        if (!silent) {
          const token = state.push('math_inline', 'math', 0);
          token.markup = '\\('; 
          token.content = state.src.slice(start, end);
        }
        state.pos = end + 2;
        return true;
      });

      md.block.ruler.before('paragraph', 'mdviewer_math_block', (state, startLine, endLine, silent) => {
        const start = state.bMarks[startLine] + state.tShift[startLine];
        if (state.src.slice(start, start + 2) !== '\\[') return false;

        const contentStart = start + 2;
        let close = -1;
        let closeLine = startLine;
        for (let line = startLine; line < endLine; line++) {
          const lineStart = line === startLine ? contentStart : state.bMarks[line] + state.tShift[line];
          const candidate = findClosingDelimiter(state.src, '\\]', lineStart);
          if (candidate !== -1 && candidate < state.eMarks[line]) {
            close = candidate;
            closeLine = line;
            break;
          }
        }
        if (close === -1) return false;
        const content = state.src.slice(contentStart, close).trim();
        if (!content) return false;
        if (silent) return true;

        const token = state.push('math_block', 'math', 0);
        token.block = true;
        token.content = content;
        token.map = [startLine, closeLine + 1];
        token.markup = '\\[';
        state.line = closeLine + 1;
        return true;
      }, { alt: ['paragraph', 'reference', 'blockquote', 'list'] });

      const render = md.renderer.render.bind(md.renderer);

      md.renderer.render = (tokens, options, env) => {
        const configuredDirection = vscode.workspace.getConfiguration('mdviewer').get('direction', 'auto');
        const direction = directions.has(configuredDirection) ? configuredDirection : 'auto';
        for (const token of tokens) {
          if (token.type === 'bullet_list_open' || token.type === 'ordered_list_open') {
            token.attrSet('dir', direction);
          }
        }
        return `<div class="mdviewer-direction-${direction}">\n${render(tokens, options, env)}</div>`;
      };

      return md;
    }
  };
}

function deactivate() {}

module.exports = { activate, deactivate };
