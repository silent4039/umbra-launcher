const { app, BrowserWindow, ipcMain, dialog } = require('electron');
const path = require('node:path');
const os = require('node:os');
const fs = require('node:fs/promises');
const { spawn } = require('node:child_process');
const { pathToFileURL } = require('node:url');
const { Library } = require('./library.cjs');
const entry = path.join(__dirname, '..', 'index.html');
const entryUrl = pathToFileURL(entry).href;
let library;
let selectedExecutable = null;
let loadError = null;
let previousCpu = os.cpus();
let pendingWrite = Promise.resolve();

function handle(channel, callback) {
  ipcMain.handle(channel, async (event, ...args) => {
    try {
      const frame = event.senderFrame;
      if (!frame || frame.parent || frame.url.split('#')[0] !== entryUrl) throw new Error('Untrusted request.');
      return { ok: true, data: await callback(...args) };
    } catch (error) {
      return { ok: false, error: error.message };
    }
  });
}

function writeLibrary(action) {
  const result = pendingWrite.then(() => {
    if (loadError) throw new Error(loadError);
    return action();
  });
  pendingWrite = result.catch(() => {});
  return result;
}

const customDataPath = app.commandLine.getSwitchValue('user-data-dir');
if (customDataPath && path.isAbsolute(customDataPath)) app.setPath('userData', customDataPath);

app.whenReady().then(async () => {
  library = new Library(path.join(app.getPath('userData'), 'library.json'));
  try { await library.load(); } catch (error) { loadError = error.message; }
  handle('library:list', async () => { await pendingWrite; if (loadError) throw new Error(loadError); return library.games; });
  handle('library:choose', async () => { const result = await dialog.showOpenDialog({ title: 'Add a game to Umbra', properties: ['openFile'], filters: [{ name: 'Windows game executable', extensions: ['exe'] }] }); selectedExecutable = result.canceled ? null : result.filePaths[0]; return selectedExecutable ? path.basename(selectedExecutable) : null; });
  handle('library:add', input => writeLibrary(async () => {
    const executable = selectedExecutable;
    const game = await library.add(input, executable);
    if (selectedExecutable === executable) selectedExecutable = null;
    return game;
  }));
  handle('library:favorite', (id, favorite) => writeLibrary(() => {
    if (typeof favorite !== 'boolean') throw new Error('Invalid favorite setting.');
    return library.update(id, { favorite });
  }));
  handle('library:remove', id => writeLibrary(() => library.remove(id)));
  handle('library:launch', id => writeLibrary(async () => {
    const game = library.games.find(item => item.id === id); if (!game) throw new Error('Game not found.');
    if (path.extname(game.executable).toLowerCase() !== '.exe' || !(await fs.stat(game.executable)).isFile()) throw new Error('The executable is no longer available.');
    await new Promise((resolve, reject) => { const child = spawn(game.executable, [], { cwd: path.dirname(game.executable), detached: true, stdio: 'ignore', shell: false }); child.once('error', reject); child.once('spawn', () => { child.unref(); resolve(); }); });
    return library.update(id, { lastPlayed: Date.now() });
  }));
  handle('system:stats', () => {
    const current = os.cpus(); let idle = 0, total = 0;
    current.forEach((cpu, i) => { const old = previousCpu[i]?.times || cpu.times; idle += cpu.times.idle - old.idle; total += Object.keys(cpu.times).reduce((sum, key) => sum + cpu.times[key] - old[key], 0); }); previousCpu = current;
    return { cpu: total > 0 ? Math.round(100 * (1 - idle / total)) : 0, cpuName: current[0]?.model || 'CPU', totalMemory: os.totalmem(), freeMemory: os.freemem(), uptime: os.uptime() };
  });
  const window = new BrowserWindow({ title: 'Umbra', width: 1480, height: 960, minWidth: 920, minHeight: 680, backgroundColor: '#0b0b0d', autoHideMenuBar: true, webPreferences: { preload: path.join(__dirname, 'preload.cjs'), contextIsolation: true, nodeIntegration: false, sandbox: true } });
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  window.webContents.on('will-navigate', event => event.preventDefault());
  await window.loadFile(entry);
});
app.on('window-all-closed', () => app.quit());
