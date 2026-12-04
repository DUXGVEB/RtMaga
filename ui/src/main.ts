import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { hydrateBootAppearance } from "./lib/bootAppearance";

hydrateBootAppearance();

const target = document.getElementById("app");
if (!target) {
  throw new Error("Missing #app mount point");
}

mount(App, { target });
