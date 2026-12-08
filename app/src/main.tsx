import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ClipToast } from "./components/ClipToast";
import "@fontsource/krona-one/latin-400.css";
import "@fontsource/krona-one/latin-ext-400.css";
import "./theme.css";
import { applyCachedTheme } from "./themes";

applyCachedTheme();

// Hide the browser's own context menu (Reload / Inspect) outside text fields; the app draws its own.
window.addEventListener("contextmenu", (e) => {
  if (!(e.target instanceof HTMLInputElement)) e.preventDefault();
});

// The clip toast window loads this page too, with the clip's name after "#clip-toast=".
const toast = location.hash.startsWith("#clip-toast=") ? decodeURIComponent(location.hash.slice(12)) : null;
if (toast !== null) document.documentElement.classList.add("toast-window");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{toast !== null ? <ClipToast name={toast} /> : <App />}</React.StrictMode>,
);
