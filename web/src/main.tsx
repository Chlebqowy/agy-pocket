import React from 'react';
import ReactDOM from 'react-dom/client';
import '@fontsource/inter/latin-400.css';
import '@fontsource/inter/latin-600.css';
import '@fontsource/space-grotesk/latin-500.css';
import '@fontsource/space-grotesk/latin-700.css';
import '@fontsource/jetbrains-mono/latin-400.css';
import './theme.css';
import './styles.css';
import { App } from './App';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);

// Installable web app: register the service worker in the built app served by a bridge (or
// any https host). Not inside the Android app, which serves its own bundled copy, and not on
// the Vite dev server. Browsers only allow it on https or localhost.
const isBuilt = Boolean(document.querySelector('script[type="module"][src*="assets/"]'));
if ('serviceWorker' in navigator && window.isSecureContext && isBuilt && !window.AndroidBridge) {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('./sw.js').catch(() => {});
  });
}
