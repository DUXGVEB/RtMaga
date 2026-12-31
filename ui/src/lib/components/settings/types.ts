import type { Settings } from "../../types";

export type SettingsTabKey =
  | "general"
  | "reader"
  | "accessibility"
  | "network"
  | "storage"
  | "system"
  | "about";

export type StorageSubTab = "source" | "manga";

export type SettingsExpandKey =
  | "accent"
  | "navOrder"
  | "readerBehavior"
  | "supplemental"
  | "feedback"
  | "diagnostics";

export interface SettingsCategoryMeta {
  id: SettingsTabKey;
  label: string;
}

export interface SettingsSearchEntry {
  id: string;
  tab: SettingsTabKey;
  title: string;
  subtitle: string;
  keywords: string;
  anchorId?: string;
  expandKey?: SettingsExpandKey;
  storageTab?: StorageSubTab;
}

export type SettingsPatchFn = (mutator: (draft: Settings) => void, debounceMs?: number) => void;
