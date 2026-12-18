/** Which computer this is, for what's said and shown differently on each. */
export const WINDOWS = /Windows/.test(navigator.userAgent);
export const COMPUTER = WINDOWS ? "PC" : "Mac";
/** Where commands are typed on it. */
export const TERMINAL = WINDOWS ? "PowerShell" : "Terminal";
