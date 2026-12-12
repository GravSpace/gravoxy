import '@fontsource-variable/geist';
import '@fontsource-variable/geist-mono';
import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';

// Mounted directly because the Rust admin listener serves a pure client SPA.
const target = document.getElementById('app');
if (!target) {
  throw new Error('missing #app mount point');
}

export default mount(App, { target });
