# Umbra

Umbra is a Windows gaming launcher with a black and white interface and a soft, flowing background. Switch off the background effects in Settings for a quieter look.

## Run locally

Install Node.js 22.12 or newer with npm, then run the following in the project folder. Once the app has started successfully, you can also double-click `Launch Umbra.cmd` to reopen it on Windows.

```powershell
npm ci
npm start
```

In the desktop app, choose **Add game**, enter its name and platform, and select the `.exe` you normally use to start it. The library is stored in Umbra's application data on this PC. Game ownership and authentication remain with each game and its platform.

For the browser preview, run `npm run preview` and open `http://127.0.0.1:4173`. The preview keeps its own library in browser storage. Executable selection, launching, and hardware stats require the Windows app.

## Current features

- Manual game entries, four cover styles, search, platform filters, sorting, and favorites.
- Launch games from their executables and see the last launched games on Home.
- Live CPU and memory usage, available RAM, and system uptime in the desktop app.

Automatic game detection, downloads, optimization tools, playtime totals, and editable per-game profiles are planned for future stages. The Downloads and Performance pages show their current status.

## Development

The renderer lives in `src/`. Electron handles native file selection and launch requests in `desktop/`, and `desktop/library.cjs` owns the local library file. See Electron's [security guide](https://www.electronjs.org/docs/latest/tutorial/security/) for the desktop window and preload settings.

```powershell
npm run check
npm test
```
