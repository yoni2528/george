import type { Conversation, Message } from "../types";

/** The full name must be spoken. No fuzzy matches or partially dictated names. */
export function shortcutName(name: string) {
  const key = name.trim().toLowerCase().replace(/\s+/g, " ");
  return /^[\p{L}\p{N}][\p{L}\p{N} -]{0,39}$/u.test(key) ? key : "";
}

export function shortcutRequest(text: string): string | undefined {
  const match = text.trim().match(/^(?:shortcut|run shortcut|קיצור|הפעל קיצור|תפעיל קיצור)\s+(.+)$/i);
  return match ? shortcutName(match[1].replace(/[.!?]$/, "")) : undefined;
}

export function savedRoute(chats: Conversation[], name: string): Message | undefined {
  if (!name) return;
  let found: Message | undefined;
  for (const chat of chats) {
    for (const message of chat.messages) {
      if (message.role !== "assistant" || message.error || message.stopped || !message.route?.length || message.shortcut !== name) continue;
      if (found) return; // Ambiguous names must never run.
      found = message;
    }
  }
  return found;
}
