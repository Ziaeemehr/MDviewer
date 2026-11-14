const assert = require('node:assert/strict');
const test = require('node:test');
const Module = require('node:module');

test('auto direction applies to list containers so markers follow Persian text', () => {
  const originalLoad = Module._load;
  let direction = 'auto';
  Module._load = function (request, parent, isMain) {
    if (request === 'vscode') return {
      workspace: {
        onDidChangeConfiguration: () => ({ dispose() {} }),
        getConfiguration: () => ({ get: () => direction })
      }
    };
    return originalLoad.call(this, request, parent, isMain);
  };

  let activate;
  try {
    ({ activate } = require('./extension'));
  } finally {
    Module._load = originalLoad;
  }

  const md = {
    inline: { ruler: { before() {} } },
    block: { ruler: { before() {} } },
    renderer: {
      render(tokens) {
        return tokens.map(token => {
          const tag = token.type === 'bullet_list_open' ? 'ul'
            : token.type === 'ordered_list_open' ? 'ol' : null;
          return tag ? `<${tag}${token.attrs?.map(([name, value]) => ` ${name}="${value}"`).join('') || ''}>` : '';
        }).join('');
      }
    }
  };
  const extension = activate({ subscriptions: [] });
  extension.extendMarkdownIt(md);
  for (const mode of ['auto', 'rtl', 'ltr']) {
    direction = mode;
    for (const [type, tag] of [['bullet_list_open', 'ul'], ['ordered_list_open', 'ol']]) {
      const list = {
        type,
        attrs: null,
        attrSet(name, value) { this.attrs = [[name, value]]; }
      };
      assert.match(md.renderer.render([list], {}, {}), new RegExp(`<${tag} dir="${mode}">`));
    }
  }
});
