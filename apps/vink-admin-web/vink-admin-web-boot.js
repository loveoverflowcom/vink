// Vink Admin bootstrap: an external module so the host's Content-Security-Policy needs no inline
// script. It only starts the WASM app; state, routes and history stay in Rust.
import init from '/vink-admin-web.js';
await init();
