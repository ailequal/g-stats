import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { buildIdOf, gtypeNameFor } from './gtype.ts';

const ext = 'file:///home/u/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io';

describe('gtypeNameFor', () => {
  it('uses the plain name in a normal install', () => {
    assert.equal(buildIdOf(`${ext}/util/gtype.js`), null);
    assert.equal(gtypeNameFor('Indicator', `${ext}/util/gtype.js`), 'GStatsIndicator');
  });

  it('adds the build id in a reloadable install', () => {
    const url = `${ext}/builds/20261218-091122-437472/util/gtype.js`;
    assert.equal(buildIdOf(url), '20261218-091122-437472');
    assert.equal(gtypeNameFor('Indicator', url), 'GStatsIndicator_20261218-091122-437472');
  });

  it('keeps names valid whatever the folder is called', () => {
    const name = gtypeNameFor('Row', `${ext}/builds/a b.c/util/gtype.js`);
    assert.match(name, /^[A-Za-z][\w+-]*$/);
  });
});
