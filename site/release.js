(function () {
  var API = 'https://api.github.com/repos/mfathy234/dawsha/releases/latest';
  document.documentElement.setAttribute('data-platform', 'windows');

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
        portable: find(/portable.*\.(exe|zip)$/i)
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
