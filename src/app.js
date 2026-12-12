'use strict';

const icons = {
  home: '<path d="m3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M9 21v-7h6v7"/>',
  library: '<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>',
  download: '<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>',
  zap: '<path d="m13 2-9 12h7l-1 8 10-12h-7l1-8z"/>',
  memory: '<rect x="5" y="5" width="14" height="14" rx="2"/><rect x="9" y="9" width="6" height="6" rx="1"/><path d="M9 2v3m6-3v3m-6 14v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3"/>',
  monitor: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4m-6-10h3l2-3 3 5 2-2h2"/>',
  profile: '<rect x="4" y="3" width="16" height="18" rx="2"/><circle cx="12" cy="9" r="2.3"/><path d="M8 17v-1a4 4 0 0 1 8 0v1"/>',
  settings: '<circle cx="12" cy="12" r="4"/><path d="M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M5 19l2-2M17 7l2-2"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="m16 16 4 4"/>', plus: '<path d="M12 5v14M5 12h14"/>',
  arrow: '<path d="M4 12h15m-6-6 6 6-6 6"/>', close: '<path d="m6 6 12 12M18 6 6 18"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  controller: '<path d="M6.5 8h11a4 4 0 0 1 3.9 3.2l.8 4a2.6 2.6 0 0 1-4.4 2.4L15.5 15h-7l-2.3 2.6a2.6 2.6 0 0 1-4.4-2.4l.8-4A4 4 0 0 1 6.5 8zM6 12h4m-2-2v4m7-2h.01m3 1h.01"/>',
  play: '<path d="m8 5 12 7-12 7z"/>',
  star: '<path d="m12 3 2.8 5.5 6.2.9-4.5 4.3 1.1 6.2L12 17l-5.6 2.9 1.1-6.2L3 9.4l6.2-.9z"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3m3 0-1 13H7L6 7m4 4v5m4-5v5"/>'
};

const pages = {
  home: ['Home', 'home'], library: ['My Library', 'library'], downloads: ['Downloads', 'download'],
  performance: ['Performance', 'zap'], ram: ['RAM Manager', 'memory'], monitor: ['System Monitor', 'monitor'],
  profiles: ['Game Profiles', 'profile'], settings: ['Settings', 'settings']
};
const platforms = ['PC', 'Steam', 'Epic Games', 'Xbox', 'GOG', 'Ubisoft Connect', 'EA', 'Other'];
const coverStyles = new Set(['lunar', 'echoes', 'fracture', 'solstice']);
const $ = selector => document.querySelector(selector);
const main = $('#main');
const search = $('#global-search');
const gameDialog = $('#game-dialog');
const form = $('#game-form');
const desktop = window.umbra;
let games = [];
let loading = true;
let libraryError = '';
let fileName = '';
let platform = '';
let favoritesOnly = false;
let sort = 'recent';
let statsTimer;
let toastTimer;
let activeView;

function icon(name) {
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[name]}</svg>`;
}

function escapeHtml(value) {
  const characters = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
  return String(value).replace(/[&<>"']/g, character => characters[character]);
}

function readLocal(key, fallback) {
  try { return JSON.parse(localStorage.getItem(key)) ?? fallback; }
  catch { return fallback; }
}

function writeLocal(key, value) { localStorage.setItem(key, JSON.stringify(value)); }

function notify(message) {
  $('#toast').textContent = message;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('#toast').textContent = ''; }, 3900);
}

function addButton(css = 'primary') {
  return `<button class="button ${css}" data-action="add">${icon('plus')} Add game</button>`;
}

function heading(title, description, action = '') {
  return `<header class="page-head"><div><h1>${title}</h1><p class="muted">${description}</p></div>${action}</header>`;
}

function empty(symbol, title, message, action = '') {
  return `<div class="empty"><div class="empty-icon">${icon(symbol)}</div><div><h3>${title}</h3><p>${message}</p></div>${action}</div>`;
}

function gameCard(game, removable = false) {
  const id = escapeHtml(game.id);
  const title = escapeHtml(game.title);
  const art = coverStyles.has(game.art) ? game.art : 'lunar';
  const launchLabel = desktop ? 'Play' : 'Desktop only';
  const remove = removable ? `<button class="icon-button" data-id="${id}" data-action="remove" aria-label="Remove ${title}" title="Remove">${icon('trash')}</button>` : '';
  return `<article class="card"><div class="card-cover ${art}">${icon('controller')}</div><div class="card-body"><h3>${title}</h3><p class="muted">${escapeHtml(game.platform)}</p><div class="card-actions"><button class="button secondary" data-id="${id}" data-action="launch" ${desktop ? '' : 'disabled'}>${icon('play')} ${launchLabel}</button><button class="icon-button" data-id="${id}" data-action="favorite" aria-label="Favorite ${title}" aria-pressed="${game.favorite}" title="Favorite">${icon('star')}</button>${remove}</div></div></article>`;
}

function libraryContent(items, filtered, removable) {
  if (loading) return empty('library', 'Loading library', 'Reading your saved games…');
  if (libraryError) return empty('library', 'Library unavailable', escapeHtml(libraryError));
  if (items.length) return `<div class="game-grid">${items.map(game => gameCard(game, removable)).join('')}</div>`;
  if (filtered) return empty('search', 'No matching games', 'Try a different search or clear your filters.');
  return empty('controller', 'Your library is empty', 'Add a game to start building your collection.', addButton('secondary'));
}

function homePage() {
  const recent = [...games].sort((a, b) => (b.lastPlayed || b.addedAt) - (a.lastPlayed || a.addedAt)).slice(0, 3);
  const latest = recent.find(game => game.lastPlayed);
  const primary = latest && desktop ? `<button class="button primary" data-action="launch" data-id="${escapeHtml(latest.id)}">${icon('play')} Play ${escapeHtml(latest.title)} again</button>` : addButton();
  return `<section class="hero" aria-labelledby="hero-title">
    <div class="hero-art" aria-hidden="true"><i class="hero-arc one"></i><i class="hero-arc two"></i><i class="hero-arc three"></i></div>
    <div class="hero-content"><p class="eyebrow"><span class="status-dot"></span> WELCOME TO UMBRA</p><h1 id="hero-title">Your games.<br><span>Your space.</span></h1><p class="hero-copy">Bring your PC games together in one library. Pick up wherever you left off.</p><div class="hero-actions">${primary}<a class="button secondary" href="#library">${icon('library')} Open library</a></div></div>
  </section>
  <div class="home-grid"><section><div class="section-head"><h2>${recent.length ? 'Recent games' : 'My library'}</h2><a class="text-link" href="#library">View library ${icon('arrow')}</a></div>${libraryContent(recent, false, false)}</section>
  <section><div class="section-head"><h2>Quick access</h2></div><div class="panel"><a class="quick-link" href="#monitor">${icon('monitor')} System monitor <span class="arrow">${icon('arrow')}</span></a><a class="quick-link" href="#settings">${icon('settings')} Appearance settings <span class="arrow">${icon('arrow')}</span></a></div></section></div>`;
}

function updateLibraryResults() {
  const query = search.value.trim().toLowerCase();
  const filtered = games.filter(game => (!query || `${game.title} ${game.platform}`.toLowerCase().includes(query)) && (!platform || game.platform === platform) && (!favoritesOnly || game.favorite));
  filtered.sort(sort === 'title' ? (a, b) => a.title.localeCompare(b.title) : (a, b) => (b.lastPlayed || b.addedAt) - (a.lastPlayed || a.addedAt));
  $('#library-results').innerHTML = libraryContent(filtered, Boolean(query || platform || favoritesOnly), true);
}

function libraryPage() {
  return `${heading('My Library', 'Find and organize the games you’ve added.', addButton())}<div class="filters">
    <select id="platform-filter" aria-label="Filter by platform"><option value="">All platforms</option>${platforms.map(name => `<option${name === platform ? ' selected' : ''}>${name}</option>`).join('')}</select>
    <select id="library-sort" aria-label="Sort games"><option value="recent" ${sort === 'recent' ? 'selected' : ''}>Most recent</option><option value="title" ${sort === 'title' ? 'selected' : ''}>Title A–Z</option></select>
    <button class="button ${favoritesOnly ? 'primary' : 'secondary'}" data-action="favorites" aria-pressed="${favoritesOnly}">${icon('star')} Favorites</button></div><div id="library-results"></div>`;
}

function systemPage(view) {
  const ramOnly = view === 'ram';
  return `${heading(pages[view][0], ramOnly ? 'See how much physical memory is in use and available.' : 'View live CPU usage, memory, and system uptime.')}${desktop ? '<div id="system-data" class="stats-grid" aria-busy="true">Reading system stats…</div>' : empty('monitor', 'Desktop app required', 'Open Umbra for Windows to read live hardware data.')}`;
}

const gib = bytes => (bytes / 1024 ** 3).toFixed(1) + ' GB';

async function refreshStats(view) {
  try {
    const stat = await desktop.stats();
    if (activeView !== view) return;
    const used = stat.totalMemory - stat.freeMemory;
    const memoryPercent = Math.round(100 * used / stat.totalMemory);
    const cpu = `<article class="panel"><h2>CPU usage</h2><strong class="stat-value">${stat.cpu}%</strong><p class="muted">${escapeHtml(stat.cpuName)}</p></article>`;
    const memory = `<article class="panel"><h2>Memory in use</h2><strong class="stat-value">${gib(used)}</strong><p class="muted">of ${gib(stat.totalMemory)} total</p><progress aria-label="Memory usage" value="${memoryPercent}" max="100"></progress></article>`;
    const available = `<article class="panel"><h2>Available memory</h2><strong class="stat-value">${gib(stat.freeMemory)}</strong></article>`;
    const uptime = `<article class="panel"><h2>Uptime</h2><strong class="stat-value">${Math.floor(stat.uptime / 3600)}h ${Math.floor(stat.uptime / 60) % 60}m</strong></article>`;
    $('#system-data').innerHTML = view === 'ram' ? memory + available : cpu + memory + uptime;
    $('#system-data').setAttribute('aria-busy', 'false');
  } catch (error) {
    if (activeView !== view) return;
    $('#system-data').textContent = `Could not read system stats. ${error.message}`;
    $('#system-data').setAttribute('aria-busy', 'false');
  }
}

function render() {
  clearInterval(statsTimer);
  const requested = location.hash.slice(1);
  const view = Object.hasOwn(pages, requested) ? requested : 'home';
  activeView = view;
  $('#breadcrumb').textContent = view === 'home' ? 'Overview' : pages[view][0];
  document.title = view === 'home' ? 'Umbra — Your games. Your space.' : `${pages[view][0]} — Umbra`;
  document.querySelectorAll('.nav-link').forEach(link => link.hash === `#${view}` ? link.setAttribute('aria-current', 'page') : link.removeAttribute('aria-current'));

  if (view === 'home') main.innerHTML = homePage();
  if (view === 'library') {
    main.innerHTML = libraryPage();
    updateLibraryResults();
  }
  if (view === 'monitor' || view === 'ram') {
    main.innerHTML = systemPage(view);
    if (desktop) {
      void refreshStats(view);
      statsTimer = setInterval(() => refreshStats(view), 1500);
    }
  }
  if (view === 'settings') main.innerHTML = `${heading('Settings', 'Customize how Umbra looks on this device.')}<section class="panel settings-row"><div><h2>Background effects</h2><p class="muted">Show the soft grayscale waves.</p></div><button class="button secondary" data-action="effects" aria-label="Background effects" aria-pressed="${document.documentElement.dataset.effects !== 'off'}">${document.documentElement.dataset.effects === 'off' ? 'Off' : 'On'}</button></section>`;
  if (view === 'downloads') main.innerHTML = `${heading('Downloads', 'Manage game downloads in their original launchers for now.')}${empty('download', 'No download manager yet', 'Game downloads and queues are planned for a later version.')}`;
  if (view === 'performance') main.innerHTML = `${heading('Performance', 'Check current hardware usage while performance tools are in development.')}${empty('zap', 'Optimization tools are planned', 'View live CPU and memory usage in the desktop app.', '<a class="button secondary" href="#monitor">Open system monitor</a>')}`;
  if (view === 'profiles') main.innerHTML = `${heading('Game Profiles', 'Per-game launch options and notes are planned for a later version.')}${libraryContent(games, false, false)}`;
}

function openDialog() {
  form.reset();
  fileName = '';
  $('#file-label').textContent = 'Choose an .exe file';
  $('#form-error').textContent = '';
  gameDialog.showModal();
  $('#game-title').focus();
}

async function updateGame(button) {
  const game = games.find(item => item.id === button.dataset.id);
  if (!game) return;
  const action = button.dataset.action;
  if (action === 'remove' && !window.confirm(`Remove “${game.title}” from Umbra?`)) return;
  button.disabled = true;
  try {
    if (action === 'favorite') {
      const updated = desktop ? await desktop.favorite(game.id, !game.favorite) : { ...game, favorite: !game.favorite };
      games = games.map(item => item.id === game.id ? updated : item);
    }
    if (action === 'remove') {
      if (desktop) await desktop.remove(game.id);
      games = games.filter(item => item.id !== game.id);
      notify('Game removed from your library.');
    }
    if (action === 'launch' && desktop) {
      const updated = await desktop.launch(game.id);
      games = games.map(item => item.id === game.id ? updated : item);
      notify(`Launched ${game.title}.`);
    }
    if (!desktop) writeLocal('umbra-library', games);
    const selector = `[data-action="${action}"][data-id="${CSS.escape(game.id)}"]`;
    render();
    ($(selector) || main).focus({ preventScroll: true });
  } catch (error) {
    notify(error.message);
    button.disabled = false;
  }
}

$('#navigation').innerHTML = Object.entries(pages).map(([view, [label, symbol]]) => `<a class="nav-link" href="#${view}" aria-label="${label}" title="${label}">${icon(symbol)}<span>${label}</span></a>`).join('');
document.querySelectorAll('[data-icon]').forEach(node => { node.innerHTML = icon(node.dataset.icon); });
document.documentElement.dataset.effects = readLocal('umbra-effects', true) ? 'on' : 'off';
if (!desktop) {
  $('#connection-label').textContent = 'Browser preview';
  $('#pick-file').disabled = true;
  $('#file-hint').textContent = 'The preview saves library entries here. Use the Windows app to link and play an executable.';
}

window.addEventListener('hashchange', () => { render(); window.scrollTo(0, 0); });
search.addEventListener('input', () => { if (activeView !== 'library') location.hash = 'library'; else updateLibraryResults(); });
document.addEventListener('keydown', event => {
  if (event.key === '/' && !event.ctrlKey && !event.metaKey && !event.altKey && !gameDialog.open && !event.target.closest('input, select, textarea, [contenteditable]')) {
    event.preventDefault();
    search.focus();
  }
});
main.addEventListener('change', event => {
  if (event.target.id === 'platform-filter') platform = event.target.value;
  if (event.target.id === 'library-sort') sort = event.target.value;
  if (activeView === 'library') updateLibraryResults();
});
main.addEventListener('click', event => {
  const button = event.target.closest('button[data-action]');
  if (!button) return;
  const action = button.dataset.action;
  if (action === 'add') openDialog();
  if (action === 'favorites') {
    favoritesOnly = !favoritesOnly;
    button.classList.toggle('primary', favoritesOnly);
    button.classList.toggle('secondary', !favoritesOnly);
    button.setAttribute('aria-pressed', favoritesOnly);
    updateLibraryResults();
  }
  if (action === 'effects') {
    const enabled = document.documentElement.dataset.effects === 'off';
    try {
      writeLocal('umbra-effects', enabled);
      document.documentElement.dataset.effects = enabled ? 'on' : 'off';
      button.textContent = enabled ? 'On' : 'Off';
      button.setAttribute('aria-pressed', enabled);
    } catch { notify('Could not save the appearance setting.'); }
  }
  if (button.dataset.id) void updateGame(button);
});

$('#close-dialog').addEventListener('click', () => gameDialog.close());
$('#cancel-dialog').addEventListener('click', () => gameDialog.close());
$('#pick-file').addEventListener('click', async () => {
  const button = $('#pick-file');
  button.disabled = true;
  try {
    fileName = await desktop.choose();
    $('#file-label').textContent = fileName || 'Choose an .exe file';
  } catch (error) { $('#form-error').textContent = error.message; }
  finally { button.disabled = false; }
});

form.addEventListener('submit', async event => {
  event.preventDefault();
  const submit = form.querySelector('[type="submit"]');
  const input = Object.fromEntries(new FormData(form));
  input.title = input.title.trim();
  $('#form-error').textContent = '';
  if (!input.title || (desktop && !fileName)) {
    $('#form-error').textContent = !input.title ? 'Enter a game name.' : 'Choose your game’s executable first.';
    return;
  }
  submit.disabled = true;
  try {
    const game = desktop ? await desktop.add(input) : { ...input, id: crypto.randomUUID(), favorite: false, lastPlayed: null, addedAt: Date.now() };
    const next = [game, ...games];
    if (!desktop) writeLocal('umbra-library', next);
    games = next;
    platform = '';
    favoritesOnly = false;
    search.value = '';
    gameDialog.close();
    if (activeView === 'library') render();
    else location.hash = 'library';
    notify(`Added ${game.title} to your library.`);
  } catch (error) { $('#form-error').textContent = error.message; }
  finally { submit.disabled = false; }
});

async function initialize() {
  render();
  try { games = desktop ? await desktop.list() : readLocal('umbra-library', []); }
  catch (error) { libraryError = error.message; }
  loading = false;
  render();
}

void initialize();
