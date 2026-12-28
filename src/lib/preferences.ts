import { emit } from "@tauri-apps/api/event";

export type AppTheme = "light" | "dark";

export const PERSIAN_FONT_OPTIONS = [
  { id: "Vazirmatn", label: "وزیرمتن (Vazirmatn)" },
  { id: "Estedad", label: "استعداد (Estedad)" },
  { id: "Sahel", label: "ساحل (Sahel)" },
  { id: "Shabnam", label: "شبنم (Shabnam)" },
  { id: "Samim", label: "صمیم (Samim)" },
  { id: "Parastoo", label: "پرستو (Parastoo)" },
  { id: "Gandom", label: "گندم (Gandom)" },
  { id: "Noto Naskh Arabic", label: "نوتو نسخ عربی (Noto Naskh Arabic)" },
] as const;

export type PersianFont = (typeof PERSIAN_FONT_OPTIONS)[number]["id"];

export const EDITOR_OPTIONS = [
  { id: "auto", label: "تشخیص خودکار (Auto)" },
  { id: "cursor", label: "Cursor" },
  { id: "vscode", label: "VS Code" },
  { id: "antigravity_ide", label: "Antigravity IDE" },
  { id: "antigravity", label: "Antigravity" },
  { id: "windsurf", label: "Windsurf" },
  { id: "zed", label: "Zed" },
  { id: "xcode", label: "Xcode" },
  { id: "default", label: "پیش‌فرض macOS" },
] as const;

export type PreferredEditor = (typeof EDITOR_OPTIONS)[number]["id"];

const THEME_KEY = "synapse.theme";
const FONT_KEY = "synapse.persianFont";
const EDITOR_KEY = "synapse.preferredEditor";

export function loadSavedTheme(): AppTheme {
  try {
    const val = localStorage.getItem(THEME_KEY);
    if (val === "dark" || val === "light") return val;
  } catch {
    // ignore storage errors
  }
  return "light";
}

export function loadSavedPersianFont(): PersianFont {
  try {
    const val = localStorage.getItem(FONT_KEY);
    if (PERSIAN_FONT_OPTIONS.some((f) => f.id === val)) {
      return val as PersianFont;
    }
  } catch {
    // ignore storage errors
  }
  return "Vazirmatn";
}

export function loadSavedEditor(): PreferredEditor {
  try {
    const val = localStorage.getItem(EDITOR_KEY);
    if (EDITOR_OPTIONS.some((e) => e.id === val)) {
      return val as PreferredEditor;
    }
  } catch {
    // ignore storage errors
  }
  return "auto";
}

export function saveSavedEditor(editor: PreferredEditor) {
  try {
    localStorage.setItem(EDITOR_KEY, editor);
  } catch {
    // ignore storage errors
  }
}

export function applyThemeAndFont(theme: AppTheme, persianFont: PersianFont) {
  const root = document.documentElement;
  if (theme === "dark") {
    root.classList.add("dark");
  } else {
    root.classList.remove("dark");
  }
  root.style.setProperty("--font-persian", `"${persianFont}"`);
}

export function saveAndBroadcastPreferences(theme: AppTheme, persianFont: PersianFont) {
  try {
    localStorage.setItem(THEME_KEY, theme);
    localStorage.setItem(FONT_KEY, persianFont);
  } catch {
    // ignore storage errors
  }
  applyThemeAndFont(theme, persianFont);
  void emit("synapse://preferences-changed", { theme, persianFont });
}
