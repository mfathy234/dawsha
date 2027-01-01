(function () {
  var API = 'https://api.github.com/repos/mfathy234/dawsha/releases/latest';
  var APPLE = 'M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701';
  // Only the first button changes with the visitor's system; the Download section always lists everything. A browser
  // does not say which processor a Mac has, so a Mac goes to the card where the two are told apart. An iPad says it is
  // a Mac too, but it has a touch screen.
  var mac = /^Mac/.test(navigator.platform || '') && !(navigator.maxTouchPoints > 1);
  document.documentElement.setAttribute('data-platform', mac ? 'mac' : 'windows');
  if (mac) {
    var arabic = document.documentElement.lang === 'ar';
    document.querySelectorAll('[data-main-download]').forEach(function (a) {
      a.removeAttribute('data-dl');
      a.removeAttribute('target');
      a.removeAttribute('rel');
      a.href = '#mac-download';
      a.querySelector('.platform-icon path').setAttribute('d', APPLE);
      a.querySelector('.download-title').textContent = arabic ? 'حمّل لماك' : 'Download for macOS';
      a.querySelector('.download-meta-text').textContent = arabic ? 'معالج Apple أو Intel' : 'Apple silicon or Intel';
    });
  }

  fetch(API, { headers: { Accept: 'application/vnd.github+json' } })
    .then(function (r) { return r.ok ? r.json() : Promise.reject(new Error(String(r.status))); })
    .then(function (rel) {
      var version = String(rel.tag_name || '').replace(/^v/, '');
      var assets = rel.assets || [];
      function find(re) {
        for (var i = 0; i < assets.length; i++) {
          if (re.test(assets[i].name)) return assets[i].browser_download_url;
        }
        return null;
      }
      var urls = {
        setup: find(/setup.*\.exe$/i),
        portable: find(/portable.*\.(exe|zip)$/i),
        'mac-arm': find(/-mac-arm64\.zip$/i),
        'mac-intel': find(/-mac-x64\.zip$/i)
      };
      document.querySelectorAll('[data-dl]').forEach(function (a) {
        var url = urls[a.getAttribute('data-dl')];
        if (url && /^https:\/\/github\.com\/mfathy234\/dawsha\/releases\/download\//.test(url)) a.href = url;
      });
      if (urls.portable) {
        var type = /\.zip$/i.test(urls.portable) ? '.zip' : '.exe';
        document.querySelectorAll('[data-portable-type]').forEach(function (el) {
          el.textContent = type;
        });
      }
      if (version) {
        document.querySelectorAll('[data-version-tag]').forEach(function (el) {
          el.textContent = 'v' + version;
        });
        document.querySelectorAll('[data-version]').forEach(function (el) {
          el.textContent = (document.documentElement.lang === 'ar' ? 'الإصدار ' : 'Version ') + version;
        });
      }
    })
    .catch(function () {});
})();
