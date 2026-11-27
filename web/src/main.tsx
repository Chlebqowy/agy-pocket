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
import { coreReady } from './core';

// The Rust core (WASM, ~150 KB, instantiates in a few ms) must be ready before the first
// render so the chat and the backdrop never paint without it. If it fails the UI still runs:
// file lists stay empty and the backdrop falls back to CSS.
coreReady.finally(() => {
  ReactDOM.createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>
  );
});
