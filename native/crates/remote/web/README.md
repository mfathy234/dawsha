# Phone page

The page Remote Access shows on a phone. The built page is committed in `../client` and is compiled into the app, so building Dawsha needs no Node.js.

To change it: `npm install`, edit, then `npm run build`. Copy `dist` over `../client`, and update the file names and routes in `../src/server.rs`: they carry a content hash so phones can keep them.

The Orchestrator's screen is plain `../assets/remote-orchestrator.js` and `.css`, loaded by the page; keep its two tags in `remote.html` when copying a build over.
