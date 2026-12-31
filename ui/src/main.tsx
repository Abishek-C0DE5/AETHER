import React from 'react';
import ReactDOM from 'react-dom/client';
import { App } from './App';
import { LauncherOverlay } from './components/LauncherOverlay';
import './styles.css';

const params = new URLSearchParams(window.location.search);
const isLauncher = params.get('window') === 'launcher';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    {isLauncher ? <LauncherOverlay /> : <App />}
  </React.StrictMode>
);
