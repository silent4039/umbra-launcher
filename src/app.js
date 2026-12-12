'use strict';

const icons = {
  home: '<path d="m3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M9 21v-7h6v7"/>',
  library: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
  monitor: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4m-6-10h3l2-3 3 5 2-2h2"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="m16 16 4 4"/>', plus: '<path d="M12 5v14M5 12h14"/>',
  arrow: '<path d="M5 12h14m-6-6 6 6-6 6"/>', close: '<path d="m6 6 12 12M18 6 6 18"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  play: '<path d="M8 5.5v13a1 1 0 0 0 1.5.9l10.4-6.5a1 1 0 0 0 0-1.8L9.5 4.6A1 1 0 0 0 8 5.5z"/>',
  star: '<path d="m12 3 2.8 5.5 6.2.9-4.5 4.3 1.1 6.2L12 17l-5.6 2.9 1.1-6.2L3 9.4l6.2-.9z"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3m3 0-1 13H7L6 7"/>',
  check: '<path d="m5 12 5 5 9-10"/>'
};

const pages = { home: ['Home', 'home'], library: ['Library', 'library'], system: ['System', 'monitor'], settings: ['Settings', 'settings'] };
const legacyPages = { monitor: 'system', ram: 'system', performance: 'system', downloads: 'home', profiles: 'library' };
const platforms = ['PC', 'Steam', 'Epic Games', 'Xbox', 'GOG', 'Ubisoft Connect', 'EA', 'Other'];
const coverStyles = new Set(['lunar', 'echoes', 'fracture', 'solstice']);

// Colour theme presets. `accent` drives buttons, highlights and focus rings; `ink` is the text colour on top of it.
const themes = {
  mono: { name: 'Mono', accent: '#f2f2f2', ink: '#0d0d0d' },
  ice: { name: 'Ice', accent: '#8ccfff', ink: '#06121c' },
  violet: { name: 'Violet', accent: '#b49bff', ink: '#120a24' },
  rose: { name: 'Rose', accent: '#ff8fbf', ink: '#24081a' },
  ember: { name: 'Ember', accent: '#ff9a5c', ink: '#1f0d02' },
  gold: { name: 'Gold', accent: '#f4cf62', ink: '#1d1602' },
  mint: { name: 'Mint', accent: '#6ee7b7', ink: '#04190f' },
  crimson: { name: 'Crimson', accent: '#ff5f6d', ink: '#1f0306' }
};
const glassLevels = {
  frosted: { name: 'Frosted', alpha: 0.72, blur: 28 },
  balanced: { name: 'Balanced', alpha: 0.5, blur: 22 },
  clear: { name: 'Clear', alpha: 0.28, blur: 16 }
};

const $ = selector => document.querySelector(selector);
const root = document.documentElement;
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
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[name]}</svg>`;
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

function timeAgo(timestamp) {
  if (!timestamp) return '';
  const minutes = Math.round((Date.now() - timestamp) / 60000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.round(hours / 24);
  return days < 30 ? `${days}d ago` : new Date(timestamp).toLocaleDateString();
}

/* ---------- Appearance ---------- */

const appearance = { theme: 'mono', glass: 'balanced', effects: true, ...readLocal('umbra-appearance', {}) };
if (typeof readLocal('umbra-effects', null) === 'boolean') appearance.effects = readLocal('umbra-effects', true);

function applyAppearance() {
  const theme = themes[appearance.theme] || themes.mono;
  const glass = glassLevels[appearance.glass] || glassLevels.balanced;
  root.style.setProperty('--accent', theme.accent);
  root.style.setProperty('--accent-ink', theme.ink);
  root.style.setProperty('--glass-alpha', glass.alpha);
  root.style.setProperty('--blur', `${glass.blur}px`);
  root.dataset.effects = appearance.effects ? 'on' : 'off';
}

function saveAppearance(change) {
  Object.assign(appearance, change);
  applyAppearance();
  try { writeLocal('umbra-appearance', appearance); }
  catch { notify('Could not save the appearance setting.'); }
}

/* ---------- Building blocks ---------- */

function heading(title, description, action = '') {
  return `<header class="page-head"><div><h1>${title}</h1>${description ? `<p class="muted">${description}</p>` : ''}</div>${action}</header>`;
}

function empty(title, message, action = '') {
  return `<div class="empty glass"><div><h3>${title}</h3><p class="muted">${message}</p></div>${action}</div>`;
}

function addButton(label = 'Add game', css = 'primary') {
  return `<button class="button ${css}" data-action="add">${icon('plus')} ${label}</button>`;
}

function playButton(game, css = 'primary', label = 'Play') {
  const disabled = desktop ? '' : 'disabled title="Launching games works in the Windows app"';
  return `<button class="button ${css}" data-id="${escapeHtml(game.id)}" data-action="launch" ${disabled}>${icon('play')} ${label}</button>`;
}

function gameCard(game, removable = false) {
  const id = escapeHtml(game.id);
  const title = escapeHtml(game.title);
  const art = coverStyles.has(game.art) ? game.art : 'lunar';
  const meta = game.lastPlayed ? `Played ${timeAgo(game.lastPlayed)}` : 'Not played yet';
  const remove = removable ? `<button class="icon-button" data-id="${id}" data-action="remove" aria-label="Remove ${title}" title="Remove from library">${icon('trash')}</button>` : '';
  return `<article class="card glass">
    <div class="card-cover ${art}"><span class="monogram" aria-hidden="true">${escapeHtml(game.title.trim().charAt(0).toUpperCase())}</span><span class="tag">${escapeHtml(game.platform)}</span>
      <button class="icon-button fav" data-id="${id}" data-action="favorite" aria-label="Favourite ${title}" aria-pressed="${game.favorite}" title="${game.favorite ? 'Remove from favourites' : 'Add to favourites'}">${icon('star')}</button></div>
    <div class="card-body"><h3>${title}</h3><p class="muted small">${meta}</p>
      <div class="card-actions">${playButton(game, 'soft')}${remove}</div></div>
  </article>`;
}

function libraryContent(items, filtered, removable) {
  if (loading) return empty('Loading your library', 'Reading your saved games…');
  if (libraryError) return empty('Library unavailable', escapeHtml(libraryError));
  if (items.length) return `<div class="game-grid">${items.map(game => gameCard(game, removable)).join('')}</div>`;
  if (filtered) return empty('No matching games', 'Try a different search or clear your filters.', '<button class="button ghost" data-action="clear-filters">Clear filters</button>');
  return empty('Your library is empty', 'Add a game and it will show up here, ready to launch.', addButton('Add your first game'));
}

const byRecent = (a, b) => (b.lastPlayed || b.addedAt) - (a.lastPlayed || a.addedAt);

/* ---------- Pages ---------- */

function homePage() {
  const recent = [...games].sort(byRecent);
  const featured = recent[0];
  let hero;
  if (loading || !featured) {
    hero = `<div class="hero-content"><p class="eyebrow">Welcome to Umbra</p><h1 id="hero-title">Your games.<br><span>Your space.</span></h1>
      <p class="hero-copy">All your PC games in one quiet place. Add one to get started.</p>
      <div class="hero-actions">${addButton('Add your first game')}</div>
      <ol class="steps"><li><b>1</b>Add a game</li><li><b>2</b>Pick its .exe</li><li><b>3</b>Hit play</li></ol></div>`;
  } else {
    const art = coverStyles.has(featured.art) ? featured.art : 'lunar';
    hero = `<div class="hero-content"><p class="eyebrow">${featured.lastPlayed ? 'Continue playing' : 'Ready to play'}</p><h1 id="hero-title" class="hero-game">${escapeHtml(featured.title)}</h1>
      <p class="hero-copy">${escapeHtml(featured.platform)} · ${featured.lastPlayed ? `Last played ${timeAgo(featured.lastPlayed)}` : 'Added to your library'}</p>
      <div class="hero-actions">${playButton(featured, 'primary large')}<a class="button ghost large" href="#library">Open library</a></div></div>
      <div class="hero-cover card-cover ${art}" aria-hidden="true"><span class="monogram">${escapeHtml(featured.title.trim().charAt(0).toUpperCase())}</span></div>`;
  }
  const favourites = games.filter(game => game.favorite).slice(0, 5);
  const favouriteList = favourites.length
    ? `<ul class="quick-list">${favourites.map(game => `<li><span>${escapeHtml(game.title)}</span>${desktop ? `<button class="icon-button small" data-id="${escapeHtml(game.id)}" data-action="launch" aria-label="Play ${escapeHtml(game.title)}" title="Play">${icon('play')}</button>` : ''}</li>`).join('')}</ul>`
    : '<p class="muted small">Star a game to pin it here.</p>';
  const system = desktop
    ? '<div id="system-glance" class="glance" aria-busy="true"><p class="muted small">Reading system stats…</p></div>'
    : '<p class="muted small">Live CPU and memory stats show up in the Windows app.</p>';
  const hasGames = games.length > 0 || loading;
  const shown = recent.length > 1 ? recent.slice(1, 7) : recent;
  const recentSection = hasGames ? `<section><div class="section-head"><h2>${recent.some(game => game.lastPlayed) ? 'Recently played' : 'Your games'}</h2>${games.length ? `<a class="text-link" href="#library">See all ${games.length} ${icon('arrow')}</a>` : ''}</div>${libraryContent(shown, false, false)}</section>` : '';
  return `<section class="hero glass" aria-labelledby="hero-title"><div class="hero-art" aria-hidden="true"><i class="hero-arc one"></i><i class="hero-arc two"></i><i class="hero-arc three"></i></div>${hero}</section>
  <div class="home-grid${hasGames ? '' : ' no-games'}">
    ${recentSection}
    <aside class="home-side">
      <section class="panel glass"><div class="section-head"><h2>Favourites</h2></div>${favouriteList}</section>
      <section class="panel glass"><div class="section-head"><h2>System</h2>${desktop ? `<a class="text-link" href="#system">Details ${icon('arrow')}</a>` : ''}</div>${system}</section>
    </aside>
  </div>`;
}

function filteredGames() {
  const query = search.value.trim().toLowerCase();
  const items = games.filter(game => (!query || `${game.title} ${game.platform}`.toLowerCase().includes(query)) && (!platform || game.platform === platform) && (!favoritesOnly || game.favorite));
  items.sort(sort === 'title' ? (a, b) => a.title.localeCompare(b.title) : byRecent);
  return { items, filtered: Boolean(query || platform || favoritesOnly) };
}

function chip(label, action, value, pressed) {
  return `<button class="chip" data-action="${action}" data-value="${escapeHtml(value)}" aria-pressed="${pressed}">${label}</button>`;
}

function libraryFilters() {
  const owned = platforms.filter(name => games.some(game => game.platform === name));
  return `${chip('All', 'platform', '', !platform && !favoritesOnly)}${chip(`${icon('star')} Favourites`, 'favorites', '', favoritesOnly)}${owned.length > 1 ? owned.map(name => chip(escapeHtml(name), 'platform', name, platform === name)).join('') : ''}`;
}

function updateLibraryResults() {
  const { items, filtered } = filteredGames();
  $('#library-results').innerHTML = libraryContent(items, filtered, true);
  $('#library-count').textContent = loading ? '' : `${items.length} of ${games.length} game${games.length === 1 ? '' : 's'}`;
  $('#library-filters').innerHTML = libraryFilters();
}

function libraryPage() {
  const sortControl = `<div class="segmented" role="group" aria-label="Sort games"><button data-action="sort" data-value="recent" aria-pressed="${sort === 'recent'}">Recent</button><button data-action="sort" data-value="title" aria-pressed="${sort === 'title'}">A–Z</button></div>`;
  return `${heading('Library', '<span id="library-count"></span>')}<div class="toolbar"><div class="chips" id="library-filters"></div>${sortControl}</div><div id="library-results"></div>`;
}

function systemPage() {
  return `${heading('System', 'Live CPU and memory usage, refreshed every couple of seconds.')}${desktop ? '<div id="system-data" class="stats-grid" aria-busy="true"><p class="muted">Reading system stats…</p></div>' : empty('Windows app required', 'Open Umbra for Windows to read live hardware data.')}`;
}

function segmented(label, action, options, current) {
  return `<div class="segmented" role="group" aria-label="${label}">${Object.entries(options).map(([key, option]) => `<button data-action="${action}" data-value="${key}" aria-pressed="${key === current}">${option.name}</button>`).join('')}</div>`;
}

function settingsPage() {
  const swatches = Object.entries(themes).map(([key, theme]) => `<button class="theme-tile" data-action="theme" data-value="${key}" data-swatch="${key}" aria-pressed="${appearance.theme === key}"><span class="theme-preview"><i></i><i></i><i></i></span><span class="theme-name">${theme.name}</span><span class="theme-check">${icon('check')}</span></button>`).join('');
  return `${heading('Settings', 'Make Umbra look the way you like. Changes save automatically.')}
  <section class="panel glass settings-section"><div class="settings-intro"><h2>Colour theme</h2><p class="muted">Sets the colour of buttons, highlights and the active page.</p></div><div class="theme-grid">${swatches}</div></section>
  <section class="panel glass settings-section"><h2>Appearance</h2>
    <div class="settings-row"><div><h3>Panel transparency</h3><p class="muted">How much of the background shows through panels.</p></div>${segmented('Panel transparency', 'glass', glassLevels, appearance.glass)}</div>
    <div class="settings-row"><div><h3>Background effects</h3><p class="muted">The soft flowing waves behind everything.</p></div><button class="switch" role="switch" data-action="effects" aria-checked="${appearance.effects}" aria-label="Background effects"><span></span></button></div>
  </section>
  <section class="panel glass settings-section"><h2>About</h2>
    <div class="settings-row"><div><h3>Umbra 0.1.0</h3><p class="muted">${desktop ? 'Your library is stored in Umbra’s app data on this PC.' : 'Browser preview. Your library is kept in this browser.'}</p></div><button class="button ghost" data-action="reset-appearance">Reset appearance</button></div>
  </section>`;
}

/* ---------- Live stats ---------- */

const gib = bytes => (bytes / 1024 ** 3).toFixed(1) + ' GB';
const meter = (label, percent) => `<div class="meter" role="meter" aria-label="${label}" aria-valuenow="${percent}" aria-valuemin="0" aria-valuemax="100"><span data-meter="${percent}"></span></div>`;

function fillMeters(container) {
  container.querySelectorAll('[data-meter]').forEach(bar => { bar.style.width = `${bar.dataset.meter}%`; });
}

async function refreshStats(view) {
  const target = view === 'home' ? $('#system-glance') : $('#system-data');
  if (!target) return;
  try {
    const stat = await desktop.stats();
    if (activeView !== view) return;
    const used = stat.totalMemory - stat.freeMemory;
    const memoryPercent = Math.round(100 * used / stat.totalMemory);
    if (view === 'home') {
      target.innerHTML = `<div class="glance-row"><span>CPU</span><b>${stat.cpu}%</b></div>${meter('CPU usage', stat.cpu)}<div class="glance-row"><span>Memory</span><b>${gib(used)} / ${gib(stat.totalMemory)}</b></div>${meter('Memory usage', memoryPercent)}`;
    } else {
      target.innerHTML = `<article class="panel glass stat"><h2>CPU</h2><strong class="stat-value">${stat.cpu}%</strong>${meter('CPU usage', stat.cpu)}<p class="muted small">${escapeHtml(stat.cpuName)}</p></article>
        <article class="panel glass stat"><h2>Memory in use</h2><strong class="stat-value">${gib(used)}</strong>${meter('Memory usage', memoryPercent)}<p class="muted small">${memoryPercent}% of ${gib(stat.totalMemory)}</p></article>
        <article class="panel glass stat"><h2>Available memory</h2><strong class="stat-value">${gib(stat.freeMemory)}</strong><p class="muted small">Free for games and apps</p></article>
        <article class="panel glass stat"><h2>Uptime</h2><strong class="stat-value">${Math.floor(stat.uptime / 3600)}h ${Math.floor(stat.uptime / 60) % 60}m</strong><p class="muted small">Since your PC last started</p></article>`;
    }
    fillMeters(target);
    target.setAttribute('aria-busy', 'false');
  } catch (error) {
    if (activeView !== view) return;
    target.textContent = `Could not read system stats. ${error.message}`;
    target.setAttribute('aria-busy', 'false');
  }
}

/* ---------- Rendering ---------- */

function render() {
  clearInterval(statsTimer);
  const requested = location.hash.slice(1);
  if (Object.hasOwn(legacyPages, requested)) { location.replace(`#${legacyPages[requested]}`); return; }
  const view = Object.hasOwn(pages, requested) ? requested : 'home';
  activeView = view;
  document.title = view === 'home' ? 'Umbra' : `${pages[view][0]} · Umbra`;
  document.querySelectorAll('.nav-link').forEach(link => link.hash === `#${view}` ? link.setAttribute('aria-current', 'page') : link.removeAttribute('aria-current'));

  if (view === 'home') main.innerHTML = homePage();
  if (view === 'library') { main.innerHTML = libraryPage(); updateLibraryResults(); }
  if (view === 'system') main.innerHTML = systemPage();
  if (view === 'settings') {
    main.innerHTML = settingsPage();
    main.querySelectorAll('[data-swatch]').forEach(tile => tile.style.setProperty('--swatch', themes[tile.dataset.swatch].accent));
  }
  if (desktop && (view === 'home' || view === 'system')) {
    void refreshStats(view);
    statsTimer = setInterval(() => refreshStats(view), 2000);
  }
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
  if (action === 'remove' && !window.confirm(`Remove “${game.title}” from Umbra? The game itself stays installed.`)) return;
  button.disabled = true;
  try {
    if (action === 'favorite') {
      const updated = desktop ? await desktop.favorite(game.id, !game.favorite) : { ...game, favorite: !game.favorite };
      games = games.map(item => item.id === game.id ? updated : item);
    }
    if (action === 'remove') {
      if (desktop) await desktop.remove(game.id);
      games = games.filter(item => item.id !== game.id);
      notify(`Removed ${game.title} from your library.`);
    }
    if (action === 'launch' && desktop) {
      const updated = await desktop.launch(game.id);
      games = games.map(item => item.id === game.id ? updated : item);
      notify(`Launching ${game.title}…`);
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

/* ---------- Events ---------- */

applyAppearance();
$('#navigation').innerHTML = Object.entries(pages).map(([view, [label, symbol]]) => `<a class="nav-link" href="#${view}" title="${label}">${icon(symbol)}<span>${label}</span></a>`).join('');
document.querySelectorAll('[data-icon]').forEach(node => { node.innerHTML = icon(node.dataset.icon); });
if (!desktop) {
  $('#connection-label').textContent = 'Browser preview';
  $('#pick-file').disabled = true;
  $('#file-hint').textContent = 'In the preview, games are saved to this browser. Use the Windows app to link and launch an .exe.';
}

window.addEventListener('hashchange', () => { render(); window.scrollTo(0, 0); });
search.addEventListener('input', () => { if (activeView !== 'library') location.hash = 'library'; else updateLibraryResults(); });
$('#topbar-add').addEventListener('click', openDialog);
document.addEventListener('keydown', event => {
  if (event.key === '/' && !event.ctrlKey && !event.metaKey && !event.altKey && !gameDialog.open && !event.target.closest('input, select, textarea, [contenteditable]')) {
    event.preventDefault();
    search.focus();
  }
});

main.addEventListener('click', event => {
  const button = event.target.closest('button[data-action]');
  if (!button) return;
  const { action, value } = button.dataset;
  if (action === 'add') openDialog();
  if (action === 'platform') { platform = value; if (!value) favoritesOnly = false; updateLibraryResults(); }
  if (action === 'favorites') { favoritesOnly = !favoritesOnly; updateLibraryResults(); }
  if (action === 'clear-filters') { platform = ''; favoritesOnly = false; search.value = ''; updateLibraryResults(); }
  if (action === 'sort') {
    sort = value;
    button.parentElement.querySelectorAll('button').forEach(item => item.setAttribute('aria-pressed', item === button));
    updateLibraryResults();
  }
  if (action === 'theme' || action === 'glass') {
    saveAppearance({ [action]: value });
    button.parentElement.querySelectorAll('button').forEach(item => item.setAttribute('aria-pressed', item === button));
  }
  if (action === 'effects') {
    saveAppearance({ effects: !appearance.effects });
    button.setAttribute('aria-checked', appearance.effects);
  }
  if (action === 'reset-appearance') { saveAppearance({ theme: 'mono', glass: 'balanced', effects: true }); render(); notify('Appearance reset.'); }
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
    button.classList.toggle('chosen', Boolean(fileName));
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
    $('#form-error').textContent = !input.title ? 'Give the game a name.' : 'Choose the game’s .exe file first.';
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
