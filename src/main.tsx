import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { App } from "./App";
import { Bar } from "./components/Bar";
import { Buddy } from "./components/Buddy";
import { Ink } from "./components/Ink";
import { Page } from "./components/Page";
import { loadChats, useStore } from "./store";
import { loadMemory, flushMemory } from "./lib/memory";
import { WINDOWS } from "./lib/system";
import { useLanguage } from "./i18n";
import "./styles.css";

// The same bundle runs in three windows: the app, the bar at the top of the screen,
// and the mark that follows the pointer.
const label = getCurrentWindow().label;
if (WINDOWS) document.documentElement.classList.add("windows");
if (label !== "main") document.documentElement.classList.add("bar-window");

// Drawn again whenever the language changes, so every word follows it.
function Root() {
  useLanguage();
  return label === "bar" ? <Bar /> : label === "buddy" ? <Buddy /> : label === "ink" ? <Ink /> : label.startsWith("page-") ? <Page /> : <App />;
}

const draw = () =>
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <Root />
    </React.StrictMode>,
  );
// Only the app keeps chats, and it opens with them.
if (label === "main") {
  window.addEventListener("pagehide", () => void flushMemory());
  void loadChats().then(() => loadMemory(useStore.getState().conversations)).finally(draw);
} else draw();
