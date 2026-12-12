const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const { Library } = require('../desktop/library.cjs');

test('saves a selected executable, updates favorites, and removes the entry', async t => {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'umbra-library-'));
  t.after(() => fs.rm(directory, { recursive: true, force: true }));
  const file = path.join(directory, 'library.json');
  const executable = path.join(directory, 'demo.exe');
  const library = new Library(file);
  await fs.writeFile(executable, 'Fixture for the library, never launched');
  assert.deepEqual(await library.load(), []);

  const fields = { title: '  Test game  ', platform: 'Steam', art: 'lunar' };
  await assert.rejects(library.add(fields, path.join(directory, 'missing.exe')), /valid game executable/);
  const game = await library.add(fields, executable);
  assert.equal(game.title, 'Test game');
  await assert.rejects(library.add(fields, executable), /already in your library/);
  await library.update(game.id, { favorite: true });

  const reopened = new Library(file);
  assert.deepEqual(await reopened.load(), [{ ...game, favorite: true }]);
  await reopened.remove(game.id);
  assert.deepEqual(await new Library(file).load(), []);
  assert.equal(await fs.readFile(executable, 'utf8'), 'Fixture for the library, never launched');
});

test('reports damaged saved data without replacing the library', async t => {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'umbra-library-'));
  t.after(() => fs.rm(directory, { recursive: true, force: true }));
  const file = path.join(directory, 'library.json');
  await fs.writeFile(file, '[null]');
  await assert.rejects(new Library(file).load(), /left untouched/);
  assert.equal(await fs.readFile(file, 'utf8'), '[null]');
});
