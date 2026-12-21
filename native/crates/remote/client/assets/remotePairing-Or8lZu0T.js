const CODE = /^[0-9]{6}$/;
function pairingLink(url, code) {
  const base = url.split("#")[0];
  return code && CODE.test(code) ? `${base}#pair=${code}` : base;
}
function pairingCodeFromHash(hash) {
  const params = new URLSearchParams(hash.replace(/^#/, ""));
  const code = params.get("pair");
  return code && CODE.test(code) ? code : null;
}
function deviceNameFromAgent(userAgent) {
  const ua = userAgent;
  const device = /iPad/.test(ua) ? "iPad" : /iPhone/.test(ua) ? "iPhone" : /Android/.test(ua) ? "Android" : /Macintosh|Mac OS X/.test(ua) ? "Mac" : /Windows/.test(ua) ? "Windows" : /Linux/.test(ua) ? "Linux" : "Browser";
  const browser = /EdgA?\//.test(ua) ? "Edge" : /SamsungBrowser\//.test(ua) ? "Samsung Internet" : /Firefox\/|FxiOS\//.test(ua) ? "Firefox" : /Chrome\/|CriOS\//.test(ua) ? "Chrome" : /Safari\//.test(ua) ? "Safari" : "";
  return browser ? `${device} · ${browser}` : device;
}
export {
  pairingLink as a,
  deviceNameFromAgent as d,
  pairingCodeFromHash as p
};
