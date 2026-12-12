const fs = require('node:fs/promises');
const path = require('node:path');
const crypto = require('node:crypto');
const PLATFORMS = ['PC', 'Steam', 'Epic Games', 'Xbox', 'GOG', 'Ubisoft Connect', 'EA', 'Other'];
const ARTS = ['lunar', 'echoes', 'fracture', 'solstice'];
function validateGame(input) {
  if (!input || typeof input.title !== 'string' || !input.title.trim() || input.title.length > 100) throw new Error('Enter a game name (up to 100 characters).');
  if (!PLATFORMS.includes(input.platform) || !ARTS.includes(input.art)) throw new Error('Choose a supported platform and cover.');
  return { title: input.title.trim(), platform: input.platform, art: input.art };
}
class Library {
  constructor(file) { this.file = file; this.games = []; }
  async load() {
    try {
      const parsed = JSON.parse(await fs.readFile(this.file, 'utf8'));
      if (!Array.isArray(parsed)) throw new Error('Invalid library data.');
      for (const game of parsed) {
        validateGame(game);
        if (typeof game.id !== 'string' || typeof game.executable !== 'string' || typeof game.favorite !== 'boolean' || !Number.isFinite(game.addedAt) || (game.lastPlayed !== null && !Number.isFinite(game.lastPlayed))) throw new Error('Invalid saved game.');
      }
      this.games = parsed;
    }
    catch (error) { if (error.code !== 'ENOENT') throw new Error('Your library could not be read. The saved file has been left untouched.'); }
    return this.games;
  }
  async save() { await fs.mkdir(path.dirname(this.file), { recursive: true }); await fs.writeFile(this.file + '.tmp', JSON.stringify(this.games, null, 2)); await fs.rename(this.file + '.tmp', this.file); }
  async add(input, executable) {
    const fields = validateGame(input);
    if (typeof executable !== 'string' || !path.isAbsolute(executable) || path.extname(executable).toLowerCase() !== '.exe' || !(await fs.stat(executable).catch(() => null))?.isFile()) throw new Error('Choose a valid game executable.');
    if (this.games.some(game => game.executable.toLowerCase() === executable.toLowerCase())) throw new Error('This game is already in your library.');
    const game = { ...fields, id: crypto.randomUUID(), executable, favorite: false, addedAt: Date.now(), lastPlayed: null };
    this.games.push(game); try { await this.save(); } catch (error) { this.games.pop(); throw error; } return game;
  }
  async update(id, change) { const game = this.games.find(item => item.id === id); if (!game) throw new Error('Game not found.'); const old = { ...game }; Object.assign(game, change); try { await this.save(); } catch (error) { Object.assign(game, old); throw error; } return game; }
  async remove(id) { const old = this.games; this.games = old.filter(game => game.id !== id); try { await this.save(); } catch (error) { this.games = old; throw error; } }
}
module.exports = { Library, validateGame };
