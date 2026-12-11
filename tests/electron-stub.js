// 单测用的 Electron 空实现:lyrics.ts 的静态 import 链会拉入 bilibili.ts/netease.ts,
// 后者 `import { net } from 'electron'`,但纯解析函数在运行时不会触达它。
// 用 esbuild --alias:electron 指到本文件,避免加载未安装二进制的真实 electron 包。
export const net = { fetch: async () => { throw new Error('electron.net unavailable in unit tests') } }
export const app = {}
export const safeStorage = {}
export const ipcMain = {}
export const BrowserWindow = class {}
export default {}
