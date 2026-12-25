import './app.css';
import { mount } from 'svelte';
import './lib/install.svelte'; // listens before the browser offers the prompt
import App from './App.svelte';

mount(App, { target: document.getElementById('app')! });
