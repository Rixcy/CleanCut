import { mount } from "svelte";
import App from "./App.svelte";
import "./app.css";
import { restore } from "./lib/storage.svelte";

await restore();
mount(App, { target: document.body });
