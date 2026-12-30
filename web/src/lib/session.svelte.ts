import type { User } from "./api";

export const session = $state({
  ready: false,
  user: null as User | null,
  setupNeeded: false,
  version: "",
});

type Theme = "auto" | "light" | "dark";
const saved = localStorage.getItem("theme");
export const theme = $state({ value: (saved === "light" || saved === "dark" ? saved : "auto") as Theme });

export function setTheme(value: Theme) {
  theme.value = value;
  localStorage.setItem("theme", value);
  document.documentElement.dataset.theme = value;
}
document.documentElement.dataset.theme = theme.value;

export const toasts = $state<{ id: number; text: string; bad: boolean }[]>([]);
let next = 0;

export function toast(text: string, bad = false) {
  const id = next++;
  toasts.push({ id, text, bad });
  setTimeout(() => {
    const index = toasts.findIndex((item) => item.id === id);
    if (index >= 0) toasts.splice(index, 1);
  }, Math.max(bad ? 7000 : 3500, text.length * 70));
}
