# Umbra

Umbra is a Windows gaming launcher with see-through glass panels over a soft, flowing background. Pick a colour theme, panel transparency, and whether the background waves show in Settings.

## Run locally

Install Node.js 22.12 or newer with npm, then run the following in the project folder. Once the app has started successfully, you can also double-click `Launch Umbra.cmd` to reopen it on Windows.

```powershell
npm ci
npm start
```

In the desktop app, choose **Add game** (top right), enter its name and platform, and select the `.exe` you normally use to start it. The library is stored in Umbra's application data on this PC. Game ownership and authentication remain with each game and its platform.

For the browser preview, run `npm run preview` and open `http://127.0.0.1:4173`. The preview keeps its own library in browser storage. Executable selection, launching, and hardware stats require the Windows app.

## Current features

- Manual game entries, four cover styles, search, platform filters, sorting, and favourites.
- Home picks up your last played game with a big Play button, plus recent games, favourites and a live system glance.
- Live CPU and memory usage, available RAM, and system uptime on the System page.
- Settings with eight colour themes, three panel transparency levels, and a background effects switch.

Automatic game detection, downloads, optimization tools, playtime totals, and editable per-game profiles are planned for future stages. They are listed under Coming soon in the sidebar.

## Development

The renderer lives in `src/`. Electron handles native file selection and launch requests in `desktop/`, and `desktop/library.cjs` owns the local library file. See Electron's [security guide](https://www.electronjs.org/docs/latest/tutorial/security/) for the desktop window and preload settings.

```powershell
npm run check
npm test
```
