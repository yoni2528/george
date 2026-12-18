import { useEffect, useState } from "react";
import { t } from "../i18n";
import { active, flushMemory, removeMemory, retryMemory, saveMemory, toggleMemory, useMemory, type Entry } from "../lib/memory";
import { IconEdit, IconTrash } from "./icons";

function Editor({ entry, close }: { entry?: Entry; close: () => void }) {
  const [cue, setCue] = useState(entry?.cue ?? "");
  const [value, setValue] = useState(entry?.value ?? "");
  const [error, setError] = useState("");
  return (
    <form className="memory-editor" onKeyDown={e => {
      if (e.key === "Escape") { e.stopPropagation(); close(); }
    }} onSubmit={e => {
      e.preventDefault();
      const issue = saveMemory({ cue, value }, entry?.id);
      if (issue) setError(issue);
      else close();
    }}>
      <label>{t("When I say (optional)")}
        <input dir="auto" autoFocus value={cue} maxLength={56} placeholder={t("For example, my browser")} onChange={e => setCue(e.target.value)} />
      </label>
      <label>{cue.trim() ? t("I mean") : t("General preference")}
        <textarea dir="auto" rows={2} required maxLength={240} value={value} onChange={e => setValue(e.target.value)}
          placeholder={cue.trim() ? "Google Chrome" : t("For example, answer briefly in Hebrew")} />
      </label>
      {error && <div role="alert">{t(error)}</div>}
      <div className="memory-actions">
        <button className="btn small primary" disabled={!value.trim()}>{t("Save")}</button>
        <button type="button" className="btn small" onClick={close}>{t("Cancel")}</button>
      </div>
    </form>
  );
}

export function MemoryPanel() {
  const { enabled, ready, error, saving, entries } = useMemory();
  const [editing, edit] = useState<string | null>(null);
  const [deleting, del] = useState<string | null>(null);
  const [query, search] = useState("");
  useEffect(() => { void flushMemory(); }, []);
  const shown = entries.filter(e => (e.cue + " " + e.value).toLowerCase().includes(query.trim().toLowerCase()));
  const saved = shown.filter(active);
  const pending = shown.filter(e => !active(e));
  const close = () => { edit(null); del(null); };
  const confirm = (id?: string) => <div className="memory-actions">
    <button className="btn small memory-danger" onClick={() => { void removeMemory(id); close(); }}>{id ? t("Yes, remove") : t("Yes, clear everything")}</button>
    <button className="btn small" onClick={close}>{t("Cancel")}</button>
  </div>;
  const row = (e: Entry) => (
    <div className="memory-item" key={e.id}>
      {editing === e.id ? <Editor entry={e} close={close} /> : <>
        <div className="memory-text">
          <small>{e.manual ? t("Saved by you") : active(e) ? t("Learned from {n} requests", { n: e.count }) : t("{n} of 3 matches", { n: e.count })}</small>
          <div>{e.cue && <><strong><bdi>{e.cue}</bdi></strong> · </>}<bdi>{e.value}</bdi></div>
        </div>
        {deleting === e.id ? confirm(e.id) : <div className="memory-actions">
          <button className="btn small" disabled={!!editing} onClick={() => { del(null); edit(e.id); }}><IconEdit size={14}/>{active(e) ? t("Edit") : t("Review")}</button>
          <button className="icon-btn" disabled={!!editing} title={t("Remove memory")} aria-label={t("Remove memory")} onClick={() => del(e.id)}><IconTrash size={16}/></button>
        </div>}
      </>}
    </div>
  );
  return <div className="panel memory-panel">
    {error && <div role="alert">{t(ready ? "Could not save memory. Try again." : "Could not read memory. The file was left untouched.")} <button className="link" onClick={retryMemory}>{t("Retry")}</button></div>}
    {ready && <>
      <section className="section">
        <div className="row">
          <div className="toggle-text">
            <div className="toggle-label">{t("Learn and use memory")}</div>
            <div className="toggle-note">{t(enabled ? "George reviews every four requests or after a pause. Three consistent matches make an item active. Your edits take priority." : "Learning and recall are paused. You can still manage saved items.")}</div>
          </div>
          <button className={"switch" + (enabled ? " on" : "")} role="switch" aria-checked={enabled} aria-label={t("Learn and use memory")} onClick={() => void toggleMemory(!enabled)}><span/></button>
        </div>
      </section>
      <div className="memory-tools">
        <input type="search" aria-label={t("Search memory")} placeholder={t("Search memory")} value={query} disabled={!!editing} onChange={e => search(e.target.value)} />
        <button className="btn small primary" disabled={!!editing} onClick={() => { close(); search(""); edit("new"); }}>{t("Add memory")}</button>
      </div>
      {editing === "new" && <section className="section"><Editor close={close} /></section>}
      {saved.length > 0 && <section className="section"><h3>{t("Saved")} · {saved.length}</h3>{saved.map(row)}</section>}
      {pending.length > 0 && <section className="section"><h3>{t("Still learning")} · {pending.length}</h3>
        <div className="toggle-note">{t("These items are not used yet. Review and save one to use it now.")}</div>{pending.map(row)}</section>}
      {!shown.length && !editing && <div className="memory-empty">{t(query ? "No matching memories" : "Nothing saved yet. Try saying “Remember that I prefer short answers.”")}</div>}
      <div className="toggle-note">{t("Memory is stored on this computer. Relevant items are shared with the model during desktop requests. Deleting memory leaves previous chats unchanged.")}</div>
      <div className="memory-tools">
        {deleting === "all" ? confirm() : !!entries.length && <button className="link memory-danger" disabled={!!editing} onClick={() => del("all")}>{t("Clear all memory")}</button>}
        <small role="status">{error ? "" : saving ? t("Saving…") : t("Saved locally")}</small>
      </div>
    </>}
  </div>;
}
