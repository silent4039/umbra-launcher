const { contextBridge, ipcRenderer } = require('electron');
const invoke = async (channel, ...args) => { const result = await ipcRenderer.invoke(channel, ...args); if (!result.ok) throw new Error(result.error); return result.data; };
contextBridge.exposeInMainWorld('umbra', {
  list: () => invoke('library:list'), choose: () => invoke('library:choose'), add: input => invoke('library:add', input),
  favorite: (id, value) => invoke('library:favorite', id, value), remove: id => invoke('library:remove', id),
  launch: id => invoke('library:launch', id), stats: () => invoke('system:stats')
});
