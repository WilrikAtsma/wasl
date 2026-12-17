import type { RemapAction } from "./types";

/** Keys with an AI symbol printed on them: 429 on the K980, 436 "AI" in Solaar's list. */
export const AI_KEY_CIDS = [429, 436];

/** Opened in the default browser, so they work without installing anything. */
export const AI_ASSISTANTS = [
  { id: "chatgpt", name: "ChatGPT", url: "https://chatgpt.com" },
  { id: "claude", name: "Claude", url: "https://claude.ai/new" },
  { id: "gemini", name: "Gemini", url: "https://gemini.google.com" },
  { id: "copilot", name: "Copilot", url: "https://copilot.com" },
  { id: "perplexity", name: "Perplexity", url: "https://www.perplexity.ai" },
  { id: "grok", name: "Grok", url: "https://grok.com" },
  { id: "deepseek", name: "DeepSeek", url: "https://chat.deepseek.com" },
  { id: "mistral", name: "Mistral", url: "https://chat.mistral.ai" },
];

export const openUrl = (url: string): RemapAction => ({ type: "command", cmd: `xdg-open ${url}` });
