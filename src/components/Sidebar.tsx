import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useStore } from "../store";
import { chatUse, short, totalOf } from "../lib/tokens";
import { IconEdit, IconMemory, IconSearch, IconSettings, IconSidebar, IconTrash } from "./icons";
import { George } from "./George";
import { t } from "../i18n";

const DAY = 86_400_000;

function group(updatedAt: number): string {
  const age = Date.now() - updatedAt;
  const midnight = new Date().setHours(0, 0, 0, 0);
  if (updatedAt >= midnight) return "Today";
  if (updatedAt >= midnight - DAY) return "Yesterday";
  if (age < 7 * DAY) return "Previous 7 days";
  if (age < 30 * DAY) return "Previous 30 days";
  return "Older";
}

/** Offers the new version once one is waiting. Chats are on disk, so they come back. */
function UpdateButton() {
  const [ready, setReady] = useState<{ version: string; notes: string } | null>(null);
  const busy = useStore((s) => Object.keys(s.running).length > 0);
  // Why the restart didn't happen, when it didn't: said on the button, not swallowed.
  const [problem, setProblem] = useState("");
  useEffect(() => {
    const check = () => void invoke<typeof ready>("update_ready").then(setReady).catch(() => {});
    check();
    const timer = setInterval(check, 5000);
    return () => clearInterval(timer);
  }, []);
  if (!ready) return null;
  return (
    <button
      className="update-btn"
      disabled={busy}
      title={problem ? problem : busy ? t("Waiting for the answer in progress to finish") : ready.version ? `${t("George {version} is ready. Your chats stay.", { version: ready.version })}\n\n${ready.notes}`.trim() : t("A new version is ready")}
      onClick={() => void invoke("update_restart").catch((e) => setProblem(t(String(e))))}
    >
      <span className="update-dot" /> {problem ? t("The update didn't start") : t("Restart to update")}
    </button>
  );
}

export function Sidebar() {
  const conversations = useStore((s) => s.conversations);
  const activeId = useStore((s) => s.activeId);
  const running = useStore((s) => s.running);
  const open = useStore((s) => s.sidebarOpen);
  const [query, setQuery] = useState("");
  const [searching, setSearching] = useState(false);

  const q = query.trim().toLowerCase();
  const sorted = [...conversations].sort((a, b) => b.updatedAt - a.updatedAt).filter((c) => !q || c.title.toLowerCase().includes(q));
  // Group names stay English keys here and are translated where shown.
  const groups: { name: string; items: typeof sorted }[] = [];
  for (const c of sorted) {
    const name = group(c.updatedAt);
    const last = groups[groups.length - 1];
    if (last?.name === name) last.items.push(c);
    else groups.push({ name, items: [c] });
  }

  if (!open) return null;
  return (
    <aside className="sidebar">
      <div className="sidebar-top" data-tauri-drag-region>
        <button className="icon-btn" title={t("Close sidebar")} onClick={() => useStore.setState({ sidebarOpen: false })}>
          <IconSidebar size={19} />
        </button>
      </div>
      <button className="side-item strong" onClick={() => useStore.getState().openConversation(null)}>
        <George size={20} /> {t("New chat")}
        <span className="side-item-end">
          <IconEdit size={16} />
        </span>
      </button>
      <button
        className="side-item"
        onClick={() => {
          setSearching(!searching);
          setQuery("");
        }}
      >
        <IconSearch size={17} /> {t("Search chats")}
      </button>
      {searching && (
        <input
          className="side-search"
          autoFocus
          placeholder={t("Search…")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => e.key === "Escape" && setSearching(false)}
        />
      )}
      <button className="side-item" aria-haspopup="dialog" onClick={() => useStore.setState({ settingsOpen: true, settingsAt: "Memory" })}>
        <IconMemory size={17} /> {t("Memory")}
      </button>
      <div className="side-list">
        {groups.map((g) => (
          <div key={g.name}>
            <div className="side-group">{t(g.name)}</div>
            {g.items.map((c) => (
              <div key={c.id} className={"side-chat" + (c.id === activeId ? " active" : "")}>
                <button className="side-chat-open" dir="auto" onClick={() => useStore.getState().openConversation(c.id)}>
                  {c.title || t("New chat")}
                </button>
                {totalOf(chatUse(c)) > 0 && <span className="side-tokens">{short(totalOf(chatUse(c)))}</span>}
                {running[c.id] ? (
                  <span className="side-live" title={t("Answering")} />
                ) : (
                  <button className="side-chat-del" title={t("Delete chat")} onClick={() => useStore.getState().deleteConversation(c.id)}>
                    <IconTrash size={15} />
                  </button>
                )}
              </div>
            ))}
          </div>
        ))}
        {!sorted.length && <div className="side-empty">{q ? t("No chats match.") : t("Your chats will show up here.")}</div>}
      </div>
      <UpdateButton />
      <button className="side-item foot" data-tour="settings" onClick={() => useStore.setState({ settingsOpen: true })}>
        <IconSettings size={17} /> {t("Settings")}
      </button>
    </aside>
  );
}
