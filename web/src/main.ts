import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';

// The app is a single page served by the Rust admin listener. Mounting rather than
// hydrating is correct here: there is no server-rendered HTML to attach to, because
// the same binary serves the API and the static files.
const target = document.getElementById('app');
if (!target) {
  throw new Error('missing #app mount point');
}

export default mount(App, { target });
